use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use aws_sdk_s3::Client;
use aws_sdk_s3::config::timeout::TimeoutConfig;
use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region, RequestChecksumCalculation};
use aws_sdk_s3::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_s3::operation::get_object::GetObjectOutput;
use aws_sdk_s3::presigning::PresigningConfig;
use aws_sdk_s3::primitives::ByteStream;
use axum::body::Body;
use futures_util::stream;
use uuid::Uuid;

use crate::UseCaseError;

const MAX_URL_EXPIRY: Duration = Duration::from_secs(15 * 60);
/// Until the answer starts, with the retries: the SDK has no limit of its own for S3. A body that stops
/// halfway is ended by its protection against stalled streams. Shorter than the 60 s of Caddy.
const OPERATION_TIMEOUT: Duration = Duration::from_secs(45);

pub struct OpenedFile {
    pub size: usize,
    pub body: Body,
}

impl From<Vec<u8>> for OpenedFile {
    fn from(bytes: Vec<u8>) -> Self {
        Self {
            size: bytes.len(),
            body: bytes.into(),
        }
    }
}

#[async_trait]
pub trait Storage: Send + Sync {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError>;
    /// `None` when there is no such file.
    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError>;
    /// As `read`, to hand over piece by piece. The one of the site never has the whole file in memory.
    async fn open(
        &self,
        workspace_id: Uuid,
        key: &str,
    ) -> Result<Option<OpenedFile>, UseCaseError> {
        Ok(self.read(workspace_id, key).await?.map(Into::into))
    }
    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError>;
    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError>;
    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError>;
}

pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
}

pub struct S3Storage {
    client: Client,
    bucket: String,
}

impl S3Storage {
    pub fn new(config: S3Config) -> Self {
        let s3_config = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .endpoint_url(config.endpoint)
            .region(Region::new(config.region))
            .credentials_provider(Credentials::new(
                config.access_key,
                config.secret_key,
                None,
                None,
                "env",
            ))
            .force_path_style(true)
            .timeout_config(
                TimeoutConfig::builder()
                    .operation_timeout(OPERATION_TIMEOUT)
                    .build(),
            )
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .build();
        Self {
            client: Client::from_conf(s3_config),
            bucket: config.bucket,
        }
    }

    async fn object(
        &self,
        workspace_id: Uuid,
        key: &str,
    ) -> Result<Option<GetObjectOutput>, UseCaseError> {
        let object = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(scoped_key(workspace_id, key)?)
            .send()
            .await;
        match object {
            Ok(object) => Ok(Some(object)),
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(|error| error.is_no_such_key()) =>
            {
                Ok(None)
            }
            Err(error) => Err(failed(error)),
        }
    }
}

fn scoped_key(workspace_id: Uuid, key: &str) -> Result<String, UseCaseError> {
    if key.contains("..") || key.split('/').any(str::is_empty) {
        return Err(UseCaseError::validation(
            "key",
            "Caminho de arquivo inválido.",
        ));
    }
    Ok(format!("{workspace_id}/{key}"))
}

fn check_expiry(expires_in: Duration) -> Result<(), UseCaseError> {
    if expires_in > MAX_URL_EXPIRY {
        return Err(UseCaseError::validation(
            "expires_in",
            "O link do arquivo pode valer no máximo 15 minutos.",
        ));
    }
    Ok(())
}

fn external(error: impl std::fmt::Display) -> UseCaseError {
    UseCaseError::ExternalService(error.to_string())
}

/// The text of the library is the same for a wrong key, a full disk and a missing bucket. Of what the
/// storage answered, only the code and the status: its message may have the path of the file.
fn failed<E: ProvideErrorMetadata>(error: SdkError<E>) -> UseCaseError {
    let mut detail = error.to_string();
    if let Some(response) = error.raw_response() {
        detail += &format!(", status {}", response.status().as_u16());
    }
    if let Some(code) = error.code() {
        detail += &format!(", {code}");
    }
    if let SdkError::DispatchFailure(failure) = &error
        && let Some(connector) = failure.as_connector_error()
    {
        let connector: &(dyn std::error::Error + 'static) = connector;
        let causes = std::iter::successors(Some(connector), |&error| error.source());
        if let Some(cause) = causes.last() {
            detail += &format!(": {cause}");
        }
    }
    UseCaseError::ExternalService(detail)
}

#[async_trait]
impl Storage for S3Storage {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(scoped_key(workspace_id, key)?)
            .content_type(content_type)
            .body(ByteStream::from(bytes))
            .send()
            .await
            .map_err(failed)?;
        Ok(())
    }

    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        let Some(object) = self.object(workspace_id, key).await? else {
            return Ok(None);
        };
        let bytes = object.body.collect().await.map_err(external)?;
        Ok(Some(bytes.to_vec()))
    }

    async fn open(
        &self,
        workspace_id: Uuid,
        key: &str,
    ) -> Result<Option<OpenedFile>, UseCaseError> {
        let Some(object) = self.object(workspace_id, key).await? else {
            return Ok(None);
        };
        let size = object
            .content_length()
            .and_then(|size| usize::try_from(size).ok())
            .ok_or_else(|| UseCaseError::ExternalService("a file without its size".into()))?;
        let pieces = stream::unfold(object.body, |mut body| async {
            Some((body.next().await?, body))
        });
        Ok(Some(OpenedFile {
            size,
            body: Body::from_stream(pieces),
        }))
    }

    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        check_expiry(expires_in)?;
        let key = scoped_key(workspace_id, key)?;
        let name = key.rsplit('/').next().unwrap_or_default();
        let request = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .response_content_disposition(format!("inline; filename=\"{name}\""))
            .key(&key)
            .presigned(PresigningConfig::expires_in(expires_in).map_err(external)?)
            .await
            .map_err(failed)?;
        Ok(request.uri().to_string())
    }

    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.client
            .delete_object()
            .bucket(&self.bucket)
            .key(scoped_key(workspace_id, key)?)
            .send()
            .await
            .map_err(failed)?;
        Ok(())
    }

    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        let mut pages = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(scoped_key(workspace_id, folder)? + "/")
            .into_paginator()
            .send();
        let root = format!("{workspace_id}/");
        let mut keys = Vec::new();
        while let Some(page) = pages.try_next().await.map_err(failed)? {
            let found = page.contents().iter().filter_map(|object| object.key());
            keys.extend(found.filter_map(|key| Some(key.strip_prefix(&root)?.to_string())));
        }
        Ok(keys)
    }
}

struct StoredObject {
    bytes: Vec<u8>,
    content_type: String,
}

#[derive(Default)]
pub struct InMemoryStorage {
    objects: Mutex<HashMap<String, StoredObject>>,
}

impl InMemoryStorage {
    pub fn get(&self, workspace_id: Uuid, key: &str) -> Option<Vec<u8>> {
        let key = scoped_key(workspace_id, key).ok()?;
        Some(self.objects.lock().ok()?.get(&key)?.bytes.clone())
    }

    pub fn content_type(&self, workspace_id: Uuid, key: &str) -> Option<String> {
        let key = scoped_key(workspace_id, key).ok()?;
        Some(self.objects.lock().ok()?.get(&key)?.content_type.clone())
    }

    fn objects(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, HashMap<String, StoredObject>>, UseCaseError> {
        self.objects
            .lock()
            .map_err(|_| UseCaseError::Internal("storage lock poisoned".into()))
    }
}

#[async_trait]
impl Storage for InMemoryStorage {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.objects()?.insert(
            scoped_key(workspace_id, key)?,
            StoredObject {
                bytes,
                content_type: content_type.to_string(),
            },
        );
        Ok(())
    }

    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        scoped_key(workspace_id, key)?;
        Ok(self.get(workspace_id, key))
    }

    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        check_expiry(expires_in)?;
        let key = scoped_key(workspace_id, key)?;
        if !self.objects()?.contains_key(&key) {
            return Err(UseCaseError::NotFound("file"));
        }
        Ok(format!(
            "memory://{key}?expires_in={}",
            expires_in.as_secs()
        ))
    }

    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.objects()?.remove(&scoped_key(workspace_id, key)?);
        Ok(())
    }

    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        let prefix = scoped_key(workspace_id, folder)? + "/";
        let root = format!("{workspace_id}/");
        Ok(self
            .objects()?
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .filter_map(|key| Some(key.strip_prefix(&root)?.to_string()))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn s3_storage() -> S3Storage {
        S3Storage::new(S3Config {
            endpoint: "http://localhost:9000".into(),
            region: "us-east-1".into(),
            bucket: "imobflix".into(),
            access_key: "dev-access".into(),
            secret_key: "dev-secret".into(),
        })
    }

    fn assert_invalid<T: std::fmt::Debug>(result: Result<T, UseCaseError>, field: &str) {
        let error = result.unwrap_err();
        assert_eq!(error.status().as_u16(), 422);
        assert_eq!(error.body().error.field.as_deref(), Some(field));
    }

    #[tokio::test]
    async fn in_memory_storage_puts_signs_and_deletes_within_the_workspace() {
        let storage = InMemoryStorage::default();
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        storage
            .put(owner, "a.pdf", b"pdf".to_vec(), "application/pdf")
            .await
            .unwrap();

        assert_eq!(storage.get(other, "a.pdf"), None);
        assert_eq!(storage.read(other, "a.pdf").await.unwrap(), None);
        let read = storage.read(owner, "a.pdf").await.unwrap();
        assert_eq!(read, Some(b"pdf".to_vec()));
        assert_invalid(storage.read(owner, "../a.pdf").await, "key");
        assert_eq!(
            storage.content_type(owner, "a.pdf").as_deref(),
            Some("application/pdf")
        );
        assert!(matches!(
            storage.presigned_get(other, "a.pdf", MINUTE).await,
            Err(UseCaseError::NotFound(_))
        ));
        storage.delete(other, "a.pdf").await.unwrap();
        assert_eq!(storage.get(owner, "a.pdf"), Some(b"pdf".to_vec()));
        let url = storage.presigned_get(owner, "a.pdf", MINUTE).await.unwrap();
        assert!(url.contains(&format!("{owner}/a.pdf")));

        storage.delete(owner, "a.pdf").await.unwrap();
        assert_eq!(storage.get(owner, "a.pdf"), None);
    }

    #[tokio::test]
    async fn s3_storage_tells_a_missing_file_from_a_failure() {
        let missing = "<Error><Code>NoSuchKey</Code><Message>no</Message></Error>";
        let server = axum::Router::new().fallback(async move |uri: axum::http::Uri| {
            let path = uri.path();
            if path.ends_with("a.png") {
                (axum::http::StatusCode::OK, "png")
            } else if path.ends_with("gone.png") {
                (axum::http::StatusCode::NOT_FOUND, missing)
            } else {
                (axum::http::StatusCode::FORBIDDEN, "")
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, server).await.unwrap() });
        let storage = S3Storage::new(S3Config {
            endpoint,
            region: "us-east-1".into(),
            bucket: "imobflix".into(),
            access_key: "dev-access".into(),
            secret_key: "dev-secret".into(),
        });
        let read = async |key| storage.read(Uuid::now_v7(), key).await;

        assert_eq!(read("a.png").await.unwrap(), Some(b"png".to_vec()));
        assert_eq!(read("gone.png").await.unwrap(), None);
        assert_eq!(read("other.png").await.unwrap_err().status().as_u16(), 502);
    }

    #[tokio::test]
    async fn a_failure_of_the_storage_says_its_status_and_code_but_not_the_file() {
        let full =
            "<Error><Code>XMinioStorageFull</Code><Message>no room for ana.pdf</Message></Error>";
        let server = axum::Router::new()
            .fallback(async move || (axum::http::StatusCode::INSUFFICIENT_STORAGE, full));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let answers = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, server).await.unwrap() });

        for (endpoint, causes) in [
            (
                answers.as_str(),
                ["status 507", "XMinioStorageFull"].as_slice(),
            ),
            (
                "http://127.0.0.1:1",
                ["dispatch failure", "refused"].as_slice(),
            ),
        ] {
            let storage = S3Storage::new(S3Config {
                endpoint: endpoint.into(),
                region: "us-east-1".into(),
                bucket: "imobflix".into(),
                access_key: "dev-access".into(),
                secret_key: "dev-secret".into(),
            });
            let error = storage.read(Uuid::now_v7(), "ana.pdf").await.unwrap_err();
            let error = error.to_string();
            for cause in causes {
                assert!(error.contains(cause), "{error}");
            }
            for private in ["ana", "dev-access", "dev-secret"] {
                assert!(!error.contains(private), "{error}");
            }
        }
    }

    #[tokio::test]
    async fn s3_storage_sends_the_content_type_so_the_browser_can_show_the_file() {
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
        let server = axum::Router::new().fallback(async move |headers: axum::http::HeaderMap| {
            sender.send(headers).await.unwrap();
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, server).await.unwrap() });
        let storage = S3Storage::new(S3Config {
            endpoint,
            region: "us-east-1".into(),
            bucket: "imobflix".into(),
            access_key: "dev-access".into(),
            secret_key: "dev-secret".into(),
        });

        storage
            .put(Uuid::now_v7(), "a.png", b"png".to_vec(), "image/png")
            .await
            .unwrap();

        let headers = receiver.recv().await.unwrap();
        assert_eq!(headers["content-type"], "image/png");
    }

    #[tokio::test]
    async fn s3_storage_lists_every_page_of_one_folder_of_the_workspace() {
        let workspace_id = Uuid::now_v7();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(2);
        let server = axum::Router::new().fallback(async move |uri: axum::http::Uri| {
            let query = uri.query().unwrap_or_default().to_string();
            let (name, more) = if query.contains("continuation-token=next") {
                ("b", "<IsTruncated>false</IsTruncated>")
            } else {
                (
                    "a",
                    "<IsTruncated>true</IsTruncated><NextContinuationToken>next</NextContinuationToken>",
                )
            };
            sender.send(query).await.unwrap();
            format!(
                "<ListBucketResult>{more}<Contents><Key>{workspace_id}/profiles/{name}.jpg</Key></Contents></ListBucketResult>"
            )
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, server).await.unwrap() });
        let storage = S3Storage::new(S3Config {
            endpoint,
            region: "us-east-1".into(),
            bucket: "imobflix".into(),
            access_key: "dev-access".into(),
            secret_key: "dev-secret".into(),
        });

        let keys = storage.list(workspace_id, "profiles").await.unwrap();

        assert_eq!(keys, ["profiles/a.jpg", "profiles/b.jpg"]);
        let query = receiver.recv().await.unwrap();
        assert!(query.contains(&format!("prefix={workspace_id}%2Fprofiles%2F")));
    }

    #[tokio::test]
    async fn s3_storage_signs_path_style_urls_under_the_workspace_without_network() {
        let workspace_id = Uuid::now_v7();
        let url = s3_storage()
            .presigned_get(workspace_id, "docs/a.pdf", MINUTE)
            .await
            .unwrap();
        assert!(url.starts_with(&format!(
            "http://localhost:9000/imobflix/{workspace_id}/docs/a.pdf?"
        )));
        assert!(url.contains("X-Amz-Signature="));
        assert!(url.contains("response-content-disposition=inline%3B%20filename%3D%22a.pdf%22"));
    }

    #[tokio::test]
    async fn rejects_url_expiry_above_15_minutes() {
        let workspace_id = Uuid::now_v7();
        let memory = InMemoryStorage::default();
        memory
            .put(workspace_id, "a.pdf", vec![], "application/pdf")
            .await
            .unwrap();
        let storages: [&dyn Storage; 2] = [&s3_storage(), &memory];
        for storage in storages {
            assert!(
                storage
                    .presigned_get(workspace_id, "a.pdf", MAX_URL_EXPIRY)
                    .await
                    .is_ok()
            );
            let too_long = MAX_URL_EXPIRY + Duration::from_secs(1);
            assert_invalid(
                storage.presigned_get(workspace_id, "a.pdf", too_long).await,
                "expires_in",
            );
        }
    }

    #[tokio::test]
    async fn every_method_rejects_unsafe_keys() {
        let workspace_id = Uuid::now_v7();
        let storages: [&dyn Storage; 2] = [&s3_storage(), &InMemoryStorage::default()];
        for storage in storages {
            for key in [
                "",
                "/a.pdf",
                "a//b.pdf",
                "a/",
                "..",
                "../other/a.pdf",
                "a/../b.pdf",
            ] {
                assert_invalid(
                    storage
                        .put(workspace_id, key, vec![], "application/pdf")
                        .await,
                    "key",
                );
                assert_invalid(
                    storage.presigned_get(workspace_id, key, MINUTE).await,
                    "key",
                );
                assert_invalid(storage.read(workspace_id, key).await, "key");
                assert_invalid(storage.delete(workspace_id, key).await, "key");
                assert_invalid(storage.list(workspace_id, key).await, "key");
            }
        }
    }
}
