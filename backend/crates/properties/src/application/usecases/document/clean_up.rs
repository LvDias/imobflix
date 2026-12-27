use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::erase_file;
use crate::application::repositories::traits::DocumentRepository;
use crate::enterprise::entities::{Authorization, DevelopmentFile, Document, RentalFile, sent_at};

/// Longer than an upload may take, because the file arrives before its row.
const UNRECORDED_FILE_RETENTION: Duration = Duration::hours(1);
const FOLDERS: [&str; 4] = [
    Document::FOLDER,
    Authorization::FOLDER,
    RentalFile::FOLDER,
    DevelopmentFile::FOLDER,
];

pub struct CleanUpDocumentsUseCase {
    document_repository: Arc<dyn DocumentRepository>,
    storage: Arc<dyn Storage>,
}

impl CleanUpDocumentsUseCase {
    pub fn new(
        document_repository: Arc<dyn DocumentRepository>,
        storage: Arc<dyn Storage>,
    ) -> Self {
        Self {
            document_repository,
            storage,
        }
    }

    /// Erases every file that nothing points to.
    pub async fn handle(&self) -> Result<(), UseCaseError> {
        let sent_before = clock::now() - UNRECORDED_FILE_RETENTION;
        for workspace_id in self.document_repository.workspace_ids().await? {
            if let Err(error) = self.clean_workspace(workspace_id, sent_before).await {
                tracing::error!(%workspace_id, %error, "files of properties were not cleaned, will run again");
            }
        }
        Ok(())
    }

    async fn clean_workspace(
        &self,
        workspace_id: Uuid,
        sent_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut keys = Vec::new();
        for folder in FOLDERS {
            keys.extend(self.storage.list(workspace_id, folder).await?);
        }
        keys.retain(|key| sent_at(key).is_some_and(|at| at < sent_before));
        let in_use = self.document_repository.keys_in_use(workspace_id).await?;
        for key in keys.iter().filter(|key| !in_use.contains(*key)) {
            erase_file(self.storage.as_ref(), workspace_id, key).await;
        }
        Ok(())
    }
}
