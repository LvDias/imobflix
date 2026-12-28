pub mod remove;
pub mod save;
pub mod show;

use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError};
use uuid::Uuid;

use super::photo::ADDRESS_LASTS;
use super::property::MANAGE_SITE;
use crate::application::ports::LogoPreparer;
use crate::application::repositories::traits::{LogoProgress, PhotoRepository};

pub struct PhotoLogoView {
    pub url: Option<String>,
    pub version: i32,
    pub can_change: bool,
    pub progress: LogoProgress,
}

#[derive(Clone)]
pub struct PhotoLogoDesk {
    pub photo_repository: Arc<dyn PhotoRepository>,
    pub storage: Arc<dyn Storage>,
    pub logo_preparer: Arc<dyn LogoPreparer>,
}

impl PhotoLogoDesk {
    async fn view(&self, actor: &Actor) -> Result<PhotoLogoView, UseCaseError> {
        let workspace_id = actor.workspace_id();
        let logo = self.photo_repository.logo(workspace_id).await?;
        let progress = self
            .photo_repository
            .logo_progress(workspace_id, logo.version);
        let progress = progress.await?;
        let url = match &logo.storage_key {
            Some(key) => {
                let url = self.storage.presigned_get(workspace_id, key, ADDRESS_LASTS);
                Some(url.await?)
            }
            None => None,
        };
        Ok(PhotoLogoView {
            url,
            version: logo.version,
            can_change: actor.require(MANAGE_SITE).is_ok(),
            progress,
        })
    }

    /// What stays behind when it fails is left to the cleanup.
    async fn erase(&self, workspace_id: Uuid, key: &str) {
        if let Err(error) = self.storage.delete(workspace_id, key).await {
            tracing::error!(%workspace_id, %error, "the file of a logo was not erased, the cleanup will");
        }
    }
}
