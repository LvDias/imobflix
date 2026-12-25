use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PhotoDesk, PhotoView};
use crate::application::audit::photo_event;
use crate::application::usecases::property::WRITE;
use crate::enterprise::value_objects::PhotoOwner;

pub struct PreparePhotoAgainRequest {
    pub owner: PhotoOwner,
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

        let found = self.desk.photo_to_write(actor, request.owner, request.id);
        let (writer, photo) = found.await?;
        let changes = AuditChanges::new().changed("preparation");
        let audit = photo_event(actor, AuditAction::Updated, &photo, changes)?;
        self.desk
            .photo_repository
            .prepare_again(&writer, &photo, audit)
            .await?;
        let data = self.desk.photo(actor, request.owner, request.id).await?;
        Ok(PreparePhotoAgainResponse { data })
    }
}
