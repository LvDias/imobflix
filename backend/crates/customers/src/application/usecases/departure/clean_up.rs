use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::PACKAGE_FOLDER;
use crate::application::repositories::traits::DeparturePackageRepository;
use crate::application::usecases::contact_document::clean_up::UNUSED_FILE_RETENTION;
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::entities::ContactDocument;

/// Deletes the files of a copy that failed, and the ones whose package was erased.
pub struct CleanUpPackagesUseCase {
    pub packages: Arc<dyn DeparturePackageRepository>,
    pub storage: Arc<dyn Storage>,
}

impl CleanUpPackagesUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for departure_id in self.packages.departure_ids().await? {
            if let Err(error) = self.clean(departure_id, now).await {
                tracing::error!(%departure_id, %error, "files of a departure were not cleaned, will run again");
            }
        }
        Ok(())
    }

    async fn clean(&self, departure_id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut keys = self.storage.list(departure_id, PACKAGE_FOLDER).await?;
        let copied_before = now - UNUSED_FILE_RETENTION;
        keys.retain(|key| ContactDocument::sent_at(key).is_some_and(|at| at < copied_before));
        let in_use = self.packages.keys_in_use(departure_id, &keys).await?;
        for key in keys.iter().filter(|key| !in_use.contains(key)) {
            delete_file(self.storage.as_ref(), departure_id, key).await;
        }
        Ok(())
    }
}
