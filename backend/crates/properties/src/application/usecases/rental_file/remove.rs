use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::RentalFileDesk;
use crate::application::audit::rental_file_event;
use crate::application::usecases::document::erase_file;
use crate::application::usecases::property::{WRITE, require_documents};

pub struct RemoveRentalFileRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub id: Uuid,
}

pub struct RemoveRentalFileUseCase {
    desk: RentalFileDesk,
}

impl RemoveRentalFileUseCase {
    pub fn new(desk: RentalFileDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveRentalFileRequest,
    ) -> Result<(), UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let ids = [request.property_id, request.rental_id, request.id];
        let writer = self.desk.property_desk.writer(actor, request.property_id);
        let writer = writer.await?;
        let file = self.desk.find(actor.workspace_id(), ids).await?;
        let audit = rental_file_event(actor, AuditAction::Deleted, &file)?;
        self.desk
            .rental_file_repository
            .remove(&writer, &file, audit)
            .await?;
        let record = file.record();
        let storage = self.desk.storage.as_ref();
        erase_file(storage, record.workspace_id, &record.storage_key).await;
        Ok(())
    }
}
