use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PhotoDesk, PhotoView};
use crate::application::audit::photo_event;
use crate::application::usecases::property::WRITE;

pub struct PreparePhotoAgainRequest {
    pub property_id: Uuid,
    pub id: Uuid,
}

pub struct PreparePhotoAgainResponse {
    pub data: PhotoView,
}

pub struct PreparePhotoAgainUseCase {
    desk: PhotoDesk,
}

impl PreparePhotoAgainUseCase {
    pub fn new(desk: PhotoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreparePhotoAgainRequest,
    ) -> Result<PreparePhotoAgainResponse, UseCaseError> {
        actor.require(WRITE)?;

        let shown = self.desk.photo(actor, request.property_id, request.id);
        let photo = shown.await?.photo;
        let changes = AuditChanges::new().changed("preparation");
        let audit = photo_event(actor, AuditAction::Updated, &photo, changes)?;
        self.desk
            .photo_repository
            .prepare_again(&photo, audit)
            .await?;
        let data = self
            .desk
            .photo(actor, request.property_id, request.id)
            .await?;
        Ok(PreparePhotoAgainResponse { data })
    }
}
