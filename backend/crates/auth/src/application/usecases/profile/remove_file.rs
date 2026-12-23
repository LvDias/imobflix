use std::sync::Arc;

use shared_kernel::{Actor, SignedInUser, Storage, UseCaseError, clock};

use super::{ProfileView, discard, find, view};
use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind};
use crate::enterprise::value_objects::ProfileFile;

pub struct RemoveProfileFileRequest {
    pub file: ProfileFile,
}

pub struct RemoveProfileFileResponse {
    pub data: ProfileView,
}

pub struct RemoveProfileFileUseCase {
    profile_repository: Arc<dyn ProfileRepository>,
    storage: Arc<dyn Storage>,
}

impl RemoveProfileFileUseCase {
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
        request: RemoveProfileFileRequest,
    ) -> Result<RemoveProfileFileResponse, UseCaseError> {
        actor.require_change()?;
        let profile = find(&self.profile_repository, actor).await?;
        if let Some(stored) = profile.file(request.file) {
            self.storage
                .delete(stored.workspace_id, &stored.key)
                .await?;
            let event = PersonEvent::by(signed_in, PersonEventKind::ProfileChanged, clock::now());
            let previous = self
                .profile_repository
                .replace_file(actor.user_id(), request.file, None, &event)
                .await?;
            discard(&self.storage, previous).await;
        }

        let data = view(&self.profile_repository, &self.storage, actor).await?;
        Ok(RemoveProfileFileResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{JPG, fixture};
    use super::super::upload_file::{UploadProfileFileRequest, UploadProfileFileUseCase};
    use super::*;

    #[tokio::test]
    async fn removes_the_file_from_the_profile_and_the_storage_and_can_be_repeated() {
        let fixture = fixture();
        let file = ProfileFile::CreciCard;
        UploadProfileFileUseCase::new(fixture.repository.clone(), fixture.storage.clone())
            .handle(
                &fixture.actor,
                &fixture.signed_in,
                UploadProfileFileRequest {
                    file,
                    bytes: JPG.to_vec(),
                },
            )
            .await
            .unwrap();
        let stored = fixture.profile().await.file(file).cloned().unwrap();
        let use_case =
            RemoveProfileFileUseCase::new(fixture.repository.clone(), fixture.storage.clone());

        for _ in 0..2 {
            use_case
                .handle(
                    &fixture.actor,
                    &fixture.signed_in,
                    RemoveProfileFileRequest { file },
                )
                .await
                .unwrap();
        }

        assert!(fixture.profile().await.file(file).is_none());
        assert_eq!(fixture.storage.get(stored.workspace_id, &stored.key), None);
        assert_eq!(fixture.events(), [PersonEventKind::ProfileChanged; 2]);
    }
}
