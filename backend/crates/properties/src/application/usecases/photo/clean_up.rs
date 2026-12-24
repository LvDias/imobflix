use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::PhotoRepository;
use crate::enterprise::entities::Photo;

/// Longer than an upload may take, because the file arrives before its row.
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

    /// Erases every file that no photo points to.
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
        let in_use = self.photo_repository.file_ids(workspace_id).await?;
        for key in keys {
            let left_behind = Photo::file_id_of(&key)
                .filter(|file_id| !in_use.contains(file_id))
                .and_then(sent_at)
                .is_some_and(|at| at < sent_before);
            if left_behind && let Err(error) = self.storage.delete(workspace_id, &key).await {
                tracing::error!(%workspace_id, %error, "a photo file was not erased, will run again");
            }
        }
        Ok(())
    }
}

fn sent_at(file_id: Uuid) -> Option<OffsetDateTime> {
    let (seconds, _) = file_id.get_timestamp()?.to_unix();
    OffsetDateTime::from_unix_timestamp(seconds.try_into().ok()?).ok()
}
