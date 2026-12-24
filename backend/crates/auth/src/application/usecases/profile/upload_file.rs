use std::sync::Arc;

use shared_kernel::{Actor, SignedInUser, Storage, UseCaseError, clock};
use uuid::Uuid;

use super::{ProfileView, discard, view};
use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind, StoredFile};
use crate::enterprise::value_objects::{ImageFile, ProfileFile};

pub struct UploadProfileFileRequest {
    pub file: ProfileFile,
    pub bytes: Vec<u8>,
}

pub struct UploadProfileFileResponse {
    pub data: ProfileView,
}

pub struct UploadProfileFileUseCase {
    profile_repository: Arc<dyn ProfileRepository>,
    storage: Arc<dyn Storage>,
}

impl UploadProfileFileUseCase {
    pub fn new(profile_repository: Arc<dyn ProfileRepository>, storage: Arc<dyn Storage>) -> Self {
        Self {
            profile_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: UploadProfileFileRequest,
    ) -> Result<UploadProfileFileResponse, UseCaseError> {
        actor.require_change()?;
        let image = ImageFile::parse(request.file, request.bytes)?;
        let event = PersonEvent::by(signed_in, PersonEventKind::ProfileChanged, clock::now());
        let stored = StoredFile {
            workspace_id: actor.workspace_id(),
            key: format!(
                "profiles/{}/{}-{}.{}",
                actor.user_id(),
                request.file.as_str(),
                Uuid::now_v7(),
                image.extension()
            ),
        };

        let content_type = image.content_type();
        self.storage
            .put(
                stored.workspace_id,
                &stored.key,
                image.into_bytes(),
                content_type,
            )
            .await?;
        let replaced = self
            .profile_repository
            .replace_file(actor.user_id(), request.file, Some(stored.clone()), &event)
            .await;
        match replaced {
            Ok(previous) => discard(&self.storage, previous).await,
            Err(error) => {
                discard(&self.storage, Some(stored)).await;
                return Err(error);
            }
        }

        let data = view(&self.profile_repository, &self.storage, actor).await?;
        Ok(UploadProfileFileResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use std::sync::Mutex;
    use std::time::Duration;

    use super::super::test_support::{Fixture, JPG, fixture};
    use super::*;

    #[derive(Default)]
    struct KeysStorage(Mutex<Vec<String>>);

    #[async_trait]
    impl Storage for KeysStorage {
        async fn put(&self, _: Uuid, key: &str, _: Vec<u8>, _: &str) -> Result<(), UseCaseError> {
            self.0.lock().unwrap().push(key.into());
            Ok(())
        }

        async fn read(&self, _: Uuid, _: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
            Err(UseCaseError::NotFound("file"))
        }

        async fn presigned_get(
            &self,
            _: Uuid,
            key: &str,
            _: Duration,
        ) -> Result<String, UseCaseError> {
            Ok(key.into())
        }

        async fn delete(&self, _: Uuid, key: &str) -> Result<(), UseCaseError> {
            self.0.lock().unwrap().retain(|kept| kept != key);
            Ok(())
        }

        async fn list(&self, _: Uuid, _: &str) -> Result<Vec<String>, UseCaseError> {
            Ok(self.0.lock().unwrap().clone())
        }
    }

    fn request(bytes: &[u8]) -> UploadProfileFileRequest {
        UploadProfileFileRequest {
            file: ProfileFile::Photo,
            bytes: bytes.to_vec(),
        }
    }

    #[tokio::test]
    async fn stores_the_photo_in_the_actor_workspace_and_deletes_the_replaced_one() {
        let fixture = fixture();
        let use_case =
            UploadProfileFileUseCase::new(fixture.repository.clone(), fixture.storage.clone());
        let stored = async |fixture: &Fixture| {
            let profile = fixture.profile().await;
            profile.file(ProfileFile::Photo).cloned().unwrap()
        };

        let response = use_case
            .handle(&fixture.actor, &fixture.signed_in, request(JPG))
            .await
            .unwrap();
        let first = stored(&fixture).await;
        assert_eq!(first.workspace_id, fixture.actor.workspace_id());
        assert!(response.data.photo_url.unwrap().contains(&first.key));
        assert_eq!(
            fixture.storage.get(first.workspace_id, &first.key),
            Some(JPG.to_vec())
        );
        assert_eq!(
            fixture
                .storage
                .content_type(first.workspace_id, &first.key)
                .as_deref(),
            Some("image/jpeg")
        );
        assert_eq!(fixture.events(), [PersonEventKind::ProfileChanged]);

        use_case
            .handle(&fixture.actor, &fixture.signed_in, request(JPG))
            .await
            .unwrap();
        let second = stored(&fixture).await;
        assert_ne!(first, second);
        assert_eq!(fixture.storage.get(first.workspace_id, &first.key), None);
        assert!(
            fixture
                .storage
                .get(second.workspace_id, &second.key)
                .is_some()
        );
    }

    #[tokio::test]
    async fn a_file_that_is_not_an_image_changes_nothing() {
        let fixture = fixture();
        let error =
            UploadProfileFileUseCase::new(fixture.repository.clone(), fixture.storage.clone())
                .handle(&fixture.actor, &fixture.signed_in, request(b"%PDF-1.7"))
                .await
                .err()
                .unwrap();

        assert_eq!(error.status().as_u16(), 422);
        assert!(fixture.events().is_empty());
        assert!(fixture.profile().await.file(ProfileFile::Photo).is_none());
    }

    #[tokio::test]
    async fn a_failed_save_leaves_no_file_behind() {
        let mut fixture = fixture();
        Arc::get_mut(&mut fixture.repository)
            .unwrap()
            .fails_to_write = true;
        let storage = Arc::new(KeysStorage::default());

        let error = UploadProfileFileUseCase::new(fixture.repository.clone(), storage.clone())
            .handle(&fixture.actor, &fixture.signed_in, request(JPG))
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 500);
        assert!(storage.0.lock().unwrap().is_empty());
    }
}
