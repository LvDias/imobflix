use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};

use super::erase_files;
use crate::application::ports::PhotoPreparer;
use crate::application::repositories::traits::{PhotoRepository, Recorded};
use crate::enterprise::entities::Photo;

/// A photo that was taken and never answered may have stopped the whole API.
const MAX_ATTEMPTS: i16 = 3;

pub struct PreparePhotoUseCase {
    photo_repository: Arc<dyn PhotoRepository>,
    storage: Arc<dyn Storage>,
    preparer: Arc<dyn PhotoPreparer>,
}

impl PreparePhotoUseCase {
    pub fn new(
        photo_repository: Arc<dyn PhotoRepository>,
        storage: Arc<dyn Storage>,
        preparer: Arc<dyn PhotoPreparer>,
    ) -> Self {
        Self {
            photo_repository,
            storage,
            preparer,
        }
    }

    /// Prepares the photo that waits for longer. False when none waits.
    pub async fn handle(&self) -> Result<bool, UseCaseError> {
        let Some((photo, attempts)) = self.photo_repository.take_next().await? else {
            return Ok(false);
        };
        if attempts > MAX_ATTEMPTS {
            self.photo_repository.record_failure(&photo).await?;
        } else if let Err(error) = self.prepare(&photo).await {
            let id = photo.record().id;
            tracing::error!(photo = %id, %error, "a photo was not prepared, will try again");
            self.photo_repository.postpone(&photo).await?;
        }
        Ok(true)
    }

    async fn prepare(&self, photo: &Photo) -> Result<(), UseCaseError> {
        let workspace_id = photo.record().workspace_id;
        let key = photo.original_key();
        let Some(original) = self.storage.read(workspace_id, &key).await? else {
            return self.photo_repository.record_failure(photo).await;
        };
        let preparer = self.preparer.clone();
        let kind = photo.record().owner.kind();
        let prepared = tokio::task::spawn_blocking(move || preparer.prepare(original, kind));
        let prepared = prepared.await;
        let Ok(Ok(versions)) = prepared else {
            return self.photo_repository.record_failure(photo).await;
        };
        for prepared in &versions {
            let key = photo.version_key(prepared.version);
            self.storage
                .put(workspace_id, &key, prepared.webp.clone(), "image/webp")
                .await?;
        }
        let recorded = self.photo_repository.record_versions(photo, &versions);
        if recorded.await? == Recorded::PhotoGone {
            erase_files(self.storage.as_ref(), photo).await;
        }
        Ok(())
    }
}
