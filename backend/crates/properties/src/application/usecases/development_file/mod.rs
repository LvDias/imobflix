pub mod list;
pub mod preview;
pub mod register;
pub mod remove;
pub mod reveal;

use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError};
use uuid::Uuid;

use super::property::PropertyDesk;
use crate::application::repositories::traits::DevelopmentFileRepository;
use crate::enterprise::entities::DevelopmentFile;

#[derive(Clone)]
pub struct DevelopmentFileDesk {
    pub property_desk: PropertyDesk,
    pub file_repository: Arc<dyn DevelopmentFileRepository>,
    pub storage: Arc<dyn Storage>,
}

impl DevelopmentFileDesk {
    async fn find(
        &self,
        actor: &Actor,
        development_id: Uuid,
        id: Uuid,
    ) -> Result<DevelopmentFile, UseCaseError> {
        let files = self
            .file_repository
            .list(actor.workspace_id(), development_id);
        let mut files = files.await?.into_iter();
        files
            .find(|file| file.record().id == id)
            .ok_or(UseCaseError::NotFound("development file"))
    }
}
