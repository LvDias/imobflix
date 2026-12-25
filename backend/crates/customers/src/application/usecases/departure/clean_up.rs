use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{PACKAGE_FOLDER, PROPERTY_PACKAGE_FOLDER};
use crate::application::repositories::traits::{
    DeparturePackageRepository, PropertyCopyRepository,
};
use crate::application::usecases::contact_document::clean_up::UNUSED_FILE_RETENTION;
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::entities::ContactDocument;

/// Deletes the files of a copy that failed, and the ones whose package was erased.
pub struct CleanUpPackagesUseCase {
    pub packages: Arc<dyn DeparturePackageRepository>,
    pub properties: Arc<dyn PropertyCopyRepository>,
    pub storage: Arc<dyn Storage>,
}

impl CleanUpPackagesUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for departure_id in self.packages.departure_ids().await? {
            for folder in [PACKAGE_FOLDER, PROPERTY_PACKAGE_FOLDER] {
                if let Err(error) = self.clean(departure_id, folder, now).await {
                    tracing::error!(%departure_id, folder, %error, "files of a departure were not cleaned, will run again");
                }
            }
        }
        Ok(())
    }

    async fn clean(
        &self,
        departure_id: Uuid,
        folder: &str,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut keys = self.storage.list(departure_id, folder).await?;
        let copied_before = now - UNUSED_FILE_RETENTION;
        keys.retain(|key| ContactDocument::sent_at(key).is_some_and(|at| at < copied_before));
        let in_use = if folder == PACKAGE_FOLDER {
            self.packages.keys_in_use(departure_id, &keys).await?
        } else {
            self.properties.keys_in_use(departure_id, &keys).await?
        };
        for key in keys.iter().filter(|key| !in_use.contains(key)) {
            delete_file(self.storage.as_ref(), departure_id, key).await;
        }
        Ok(())
    }
}
