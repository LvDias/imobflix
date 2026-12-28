use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};

use super::erase_files;
use crate::application::ports::PhotoPreparer;
use crate::application::repositories::traits::{PhotoRepository, Recorded};
use crate::enterprise::entities::{Photo, PhotoLogo};
use crate::enterprise::value_objects::PhotoStatus;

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
        let Some(taken) = self.photo_repository.take_next().await? else {
            return Ok(false);
        };
        let photo = &taken.photo;
        if taken.attempts > MAX_ATTEMPTS {
            self.give_up(&photo.with_logo(taken.logo.version)).await?;
        } else if let Err(error) = self.prepare(photo, taken.logo).await {
            let id = photo.record().id;
            tracing::error!(photo = %id, %error, "a photo was not prepared, will try again");
            self.photo_repository.postpone(photo).await?;
        }
        Ok(true)
    }

    /// A ready photo only stays without the logo of now, and nobody is told: the log is where it is found.
    async fn give_up(&self, photo: &Photo) -> Result<(), UseCaseError> {
        if photo.record().status == PhotoStatus::Ready {
            tracing::error!(photo = %photo.record().id, "a photo was not made again with the logo of now");
        }
        self.photo_repository.record_failure(photo).await
    }

    async fn prepare(&self, taken: &Photo, logo: PhotoLogo) -> Result<(), UseCaseError> {
        let workspace_id = taken.record().workspace_id;
        let drawn = match &logo.storage_key {
            Some(key) => self.storage.read(workspace_id, key).await?,
            None => None,
        };
        let mut photo = taken.with_logo(logo.version);
        if logo.storage_key.is_some() && drawn.is_none() {
            // Changed since it was read, and then the photo is behind the next one. A new photo does not wait for it.
            if taken.record().status == PhotoStatus::Ready {
                return self.give_up(&photo).await;
            }
            photo = taken.with_logo(0);
        }
        let key = photo.original_key();
        let Some(original) = self.storage.read(workspace_id, &key).await? else {
            return self.give_up(&photo).await;
        };
        let preparer = self.preparer.clone();
        let kind = photo.record().owner.kind();
        let prepared = tokio::task::spawn_blocking(move || preparer.prepare(original, kind, drawn));
        let prepared = prepared.await;
        let Ok(Ok(versions)) = prepared else {
            return self.give_up(&photo).await;
        };
        for prepared in &versions {
            let key = photo.version_key(prepared.version);
            self.storage
                .put(workspace_id, &key, prepared.webp.clone(), "image/webp")
                .await?;
        }
        match self
            .photo_repository
            .record_versions(&photo, &versions)
            .await?
        {
            Recorded::Saved => self.erase_replaced(taken, &photo).await,
            Recorded::Ignored => {}
            Recorded::PhotoGone => erase_files(self.storage.as_ref(), &photo).await,
        }
        Ok(())
    }

    /// The versions with another logo. What stays behind when it fails is left to the cleanup.
    async fn erase_replaced(&self, before: &Photo, now: &Photo) {
        if before.record().logo_version == now.record().logo_version {
            return;
        }
        let workspace_id = before.record().workspace_id;
        for version in &before.record().versions {
            let key = before.version_key(*version);
            if let Err(error) = self.storage.delete(workspace_id, &key).await {
                tracing::error!(%workspace_id, %error, "a replaced photo was not erased, the cleanup will");
            }
        }
    }
}
