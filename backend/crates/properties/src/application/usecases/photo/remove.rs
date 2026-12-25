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

        let shown = self.desk.photo(actor, request.owner, request.id);
        let photo = shown.await?.photo;
        let audit = photo_event(actor, AuditAction::Deleted, &photo, AuditChanges::new())?;
        self.desk.photo_repository.remove(&photo, audit).await?;
        erase_files(self.desk.storage.as_ref(), &photo).await;
        Ok(())
    }
}
