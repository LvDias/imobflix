use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PhotoDesk, erase_files};
use crate::application::audit::photo_event;
use crate::application::usecases::property::WRITE;
use crate::enterprise::value_objects::PhotoOwner;

pub struct RemovePhotoRequest {
    pub owner: PhotoOwner,
    pub id: Uuid,
}

pub struct RemovePhotoUseCase {
    desk: PhotoDesk,
}

impl RemovePhotoUseCase {
    pub fn new(desk: PhotoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePhotoRequest,
    ) -> Result<(), UseCaseError> {
        actor.require(WRITE)?;

        let found = self.desk.photo_to_write(actor, request.owner, request.id);
        let (writer, photo) = found.await?;
        let audit = photo_event(actor, AuditAction::Deleted, &photo, AuditChanges::new())?;
        self.desk
            .photo_repository
            .remove(&writer, &photo, audit)
            .await?;
        erase_files(self.desk.storage.as_ref(), &photo).await;
        Ok(())
    }
}
