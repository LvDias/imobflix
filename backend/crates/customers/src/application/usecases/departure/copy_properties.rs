use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{PROPERTY_PACKAGE_FOLDER, copy_checked};
use crate::application::ports::StuckProperty;
use crate::application::repositories::traits::{
    PropertyCopyRepository, PropertyFile, PropertyFileCopy, PropertyToCopy,
};
use crate::application::usecases::contact_document::delete_file;

/// Copies the properties of who left to a package of each one, outside the agency.
pub struct CopyPropertiesUseCase {
    pub properties: Arc<dyn PropertyCopyRepository>,
    pub storage: Arc<dyn Storage>,
}

impl CopyPropertiesUseCase {
    /// The ones that wait for a file.
    pub async fn handle(&self, now: OffsetDateTime) -> Result<Vec<StuckProperty>, UseCaseError> {
        let mut stuck = Vec::new();
        let waiting = self.properties.waiting().await?;
        let (rented, waiting): (Vec<_>, Vec<_>) = waiting
            .into_iter()
            .partition(|property| property.has_rental_in_force);
        if !rented.is_empty() {
            let properties = rented.len();
            tracing::warn!(
                properties,
                "properties of who left wait, with a rental in force"
            );
        }
        for property in waiting {
            if let Err(error) = self.copy(&property, now).await {
                let departure_id = property.departure_id;
                tracing::error!(%departure_id, property_id = %property.property_id, %error, "a property of who left was not copied, will run again");
                if let UseCaseError::ExternalService(_) = error {
                    stuck.push(StuckProperty {
                        departure_id,
                        property_id: property.property_id,
                    });
                }
            }
        }
        Ok(stuck)
    }

    async fn copy(
        &self,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let Some(files) = self.properties.files(property, now).await? else {
            return Ok(());
        };
        let copied = files.iter().filter(|file| file.storage_key.is_some());
        let bytes: i64 = copied.map(|file| file.size_bytes).sum();
        if !self.properties.has_room_for(bytes)? {
            return Err(UseCaseError::Internal(
                "the disk has no room for the copy".into(),
            ));
        }
        let mut copies = Vec::new();
        let written = match self.copy_files(property, files, &mut copies).await {
            Ok(()) => self.properties.store(property, &copies, now).await,
            Err(error) => Err(error),
        };
        if !matches!(written, Ok(true)) {
            self.erase_copies(property.departure_id, &copies).await;
        }
        written.map(|_| ())
    }

    async fn copy_files(
        &self,
        property: &PropertyToCopy,
        files: Vec<PropertyFile>,
        copies: &mut Vec<PropertyFileCopy>,
    ) -> Result<(), UseCaseError> {
        for file in files {
            let Some(key) = file.storage_key.as_deref() else {
                continue;
            };
            let id = Uuid::now_v7();
            // The original of a photo has no extension.
            let ending = key.rsplit(['/', '.']).next().unwrap_or_default();
            let storage_key = format!("{PROPERTY_PACKAGE_FOLDER}/{id}.{ending}");
            let from = (property.workspace_id, key);
            let to = (property.departure_id, storage_key.as_str());
            let storage = self.storage.as_ref();
            let expected = file.sha256.as_deref();
            let copied = copy_checked(storage, from, to, &file.content_type, expected).await?;
            let is_whole = copied.as_ref().is_some_and(|(sha256, _)| {
                expected.is_none_or(|expected| expected == sha256.as_slice())
            });
            if file.is_given_up && !is_whole {
                continue;
            }
            // Unlike a customer, it waits whole: who left would not know what is missing.
            let Some((sha256, size_bytes)) = copied else {
                return Err(UseCaseError::ExternalService(
                    "a file of a property does not exist".into(),
                ));
            };
            if expected.is_some_and(|expected| expected != sha256) {
                return Err(UseCaseError::ExternalService(
                    "a photo of a property is not the one that was sent".into(),
                ));
            }
            copies.push(PropertyFileCopy {
                id,
                file,
                storage_key,
                sha256,
                size_bytes,
            });
        }
        Ok(())
    }

    /// Of this run alone. After an error the package may have been written: what it uses stays, and what cannot be
    /// checked is left for the cleanup.
    async fn erase_copies(&self, departure_id: Uuid, copies: &[PropertyFileCopy]) {
        let keys: Vec<_> = copies.iter().map(|copy| copy.storage_key.clone()).collect();
        let in_use = match self.properties.keys_in_use(departure_id, &keys).await {
            Ok(in_use) => in_use,
            Err(error) => {
                tracing::warn!(%departure_id, %error, "copies of a property were not erased, the cleanup will");
                return;
            }
        };
        for key in keys.iter().filter(|key| !in_use.contains(key)) {
            delete_file(self.storage.as_ref(), departure_id, key).await;
        }
    }
}
