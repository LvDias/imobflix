use std::time::Duration;

use async_trait::async_trait;
use shared_kernel::{OpenedFile, S3Config, S3Storage, Storage, UseCaseError};
use uuid::Uuid;

pub struct StorageConfig {
    pub internal: S3Config,
    pub public_endpoint: String,
}

pub struct PublicUrlStorage {
    internal: S3Storage,
    public: S3Storage,
}

impl PublicUrlStorage {
    pub fn new(config: StorageConfig) -> Self {
        let public = S3Config {
            endpoint: config.public_endpoint,
            region: config.internal.region.clone(),
            bucket: config.internal.bucket.clone(),
            access_key: config.internal.access_key.clone(),
            secret_key: config.internal.secret_key.clone(),
        };
        Self {
            internal: S3Storage::new(config.internal),
            public: S3Storage::new(public),
        }
    }
}

#[async_trait]
impl Storage for PublicUrlStorage {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.internal
            .put(workspace_id, key, bytes, content_type)
            .await
    }

    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.internal.read(workspace_id, key).await
    }

    async fn open(
        &self,
        workspace_id: Uuid,
        key: &str,
    ) -> Result<Option<OpenedFile>, UseCaseError> {
        self.internal.open(workspace_id, key).await
    }

    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        self.public
            .presigned_get(workspace_id, key, expires_in)
            .await
    }

    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.internal.delete(workspace_id, key).await
    }

    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.internal.list(workspace_id, folder).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn signed_urls_use_the_address_the_browser_reaches() {
        let storage = PublicUrlStorage::new(StorageConfig {
            internal: S3Config {
                endpoint: "http://rustfs:9000".into(),
                region: "us-east-1".into(),
                bucket: "private".into(),
                access_key: "dev-access".into(),
                secret_key: "dev-secret".into(),
            },
            public_endpoint: "http://localhost:9100".into(),
        });
        let workspace_id = Uuid::now_v7();

        let url = storage
            .presigned_get(workspace_id, "a.jpg", Duration::from_secs(60))
            .await
            .unwrap();

        assert!(url.starts_with(&format!(
            "http://localhost:9100/private/{workspace_id}/a.jpg?"
        )));
    }
}
