use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::PhotoRepository;
use crate::enterprise::entities::{Photo, PhotoLogo};

/// Longer than an upload may take, because the file arrives before its row, and than the address of a photo lasts, because
/// a page may still show the versions with another logo.
const UNRECORDED_FILE_RETENTION: Duration = Duration::hours(1);

pub struct CleanUpPhotosUseCase {
    photo_repository: Arc<dyn PhotoRepository>,
    storage: Arc<dyn Storage>,
}

impl CleanUpPhotosUseCase {
    pub fn new(photo_repository: Arc<dyn PhotoRepository>, storage: Arc<dyn Storage>) -> Self {
        Self {
            photo_repository,
            storage,
        }
    }

    /// Erases every file that no photo points to, and the logos that were replaced.
    pub async fn handle(&self) -> Result<(), UseCaseError> {
        let sent_before = clock::now() - UNRECORDED_FILE_RETENTION;
        for workspace_id in self.photo_repository.workspace_ids().await? {
            if let Err(error) = self.clean_workspace(workspace_id, sent_before).await {
                tracing::error!(%workspace_id, %error, "photo files were not cleaned, will run again");
            }
        }
        Ok(())
    }

    async fn clean_workspace(
        &self,
        workspace_id: Uuid,
        sent_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let keys = self.storage.list(workspace_id, Photo::FOLDER).await?;
        let in_use = self.photo_repository.logo_versions(workspace_id).await?;
        for key in keys {
            let Some(file_id) = Photo::file_id_of(&key) else {
                continue;
            };
            let left_behind = match in_use.get(&file_id) {
                // With a logo after the last one that ended, it may be the one being made now.
                Some(logo) => {
                    Photo::logo_version_of(&key)
                        .is_some_and(|version| version != logo.shown && version <= logo.ended)
                        && logo.since.is_some_and(|at| at < sent_before)
                }
                None => sent_at(file_id).is_some_and(|at| at < sent_before),
            };
            if left_behind {
                self.erase(workspace_id, &key).await;
            }
        }
        // Listed before the row is read, so that the one of now is never taken for an old one.
        let logos = self.storage.list(workspace_id, PhotoLogo::FOLDER).await?;
        let logo = self.photo_repository.logo(workspace_id).await?.storage_key;
        for key in logos {
            let is_old = PhotoLogo::file_id_of(&key)
                .and_then(sent_at)
                .is_some_and(|at| at < sent_before);
            if is_old && logo.as_ref() != Some(&key) {
                self.erase(workspace_id, &key).await;
            }
        }
        Ok(())
    }

    async fn erase(&self, workspace_id: Uuid, key: &str) {
        if let Err(error) = self.storage.delete(workspace_id, key).await {
            tracing::error!(%workspace_id, %error, "a photo file was not erased, will run again");
        }
    }
}

fn sent_at(file_id: Uuid) -> Option<OffsetDateTime> {
    let (seconds, _) = file_id.get_timestamp()?.to_unix();
    OffsetDateTime::from_unix_timestamp(seconds.try_into().ok()?).ok()
}
