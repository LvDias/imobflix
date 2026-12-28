use shared_kernel::{Actor, AuditAction, UseCaseError};

use super::{PhotoLogoDesk, PhotoLogoView};
use crate::application::audit::photo_logo_event;
use crate::application::repositories::traits::PhotoLogoChange;
use crate::application::usecases::property::MANAGE_SITE;

pub struct RemovePhotoLogoRequest {
    pub version: i32,
}

pub struct RemovePhotoLogoResponse {
    pub data: PhotoLogoView,
}

pub struct RemovePhotoLogoUseCase {
    desk: PhotoLogoDesk,
}

impl RemovePhotoLogoUseCase {
    pub fn new(desk: PhotoLogoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePhotoLogoRequest,
    ) -> Result<RemovePhotoLogoResponse, UseCaseError> {
        actor.require(MANAGE_SITE)?;
        let audit = photo_logo_event(actor, AuditAction::Deleted)?;
        let change = PhotoLogoChange {
            version: request.version,
            storage_key: None,
        };
        let replaced = self
            .desk
            .photo_repository
            .change_logo(actor, &change, audit)
            .await?;
        if let Some(key) = replaced {
            self.desk.erase(actor.workspace_id(), &key).await;
        }
        let data = self.desk.view(actor).await?;
        Ok(RemovePhotoLogoResponse { data })
    }
}
