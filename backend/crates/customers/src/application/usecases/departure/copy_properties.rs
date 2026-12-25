use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{PROPERTY_PACKAGE_FOLDER, copy_checked};
use crate::application::repositories::traits::{
    PropertyCopyRepository, PropertyFileCopy, PropertyToCopy,
};

/// Copies the properties of who left to a package of each one, outside the agency.
pub struct CopyPropertiesUseCase {
    pub properties: Arc<dyn PropertyCopyRepository>,
    pub storage: Arc<dyn Storage>,
}

impl CopyPropertiesUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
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
                tracing::error!(%departure_id, %error, "a property of who left was not copied, will run again");
            }
        }
        Ok(())
    }

    async fn copy(
        &self,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let Some(files) = self.properties.files(property).await? else {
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
            let copied = copy_checked(storage, from, to, &file.content_type, None).await?;
            // Unlike a customer, it waits whole: who left would not know what is missing.
            let Some((sha256, size_bytes)) = copied else {
                return Err(UseCaseError::ExternalService(
                    "a file of a property does not exist".into(),
                ));
            };
            copies.push(PropertyFileCopy {
                id,
                file,
                storage_key,
                sha256,
                size_bytes,
            });
        }
        // The files of a package that was not written are leftovers for the cleanup.
        self.properties.store(property, &copies, now).await?;
        Ok(())
    }
}
