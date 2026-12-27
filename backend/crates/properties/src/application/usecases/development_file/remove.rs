use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::DevelopmentFileDesk;
use crate::application::audit::development_file_event;
use crate::application::usecases::document::erase_file;
use crate::application::usecases::property::WRITE;

pub struct RemoveDevelopmentFileRequest {
    pub development_id: Uuid,
    pub id: Uuid,
}

pub struct RemoveDevelopmentFileUseCase {
    desk: DevelopmentFileDesk,
}

impl RemoveDevelopmentFileUseCase {
    pub fn new(desk: DevelopmentFileDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveDevelopmentFileRequest,
    ) -> Result<(), UseCaseError> {
        actor.require(WRITE)?;

        let desk = &self.desk;
        let file = desk.find(actor, request.development_id, request.id).await?;
        let audit = development_file_event(actor, AuditAction::Deleted, &file)?;
        desk.file_repository.remove(&file, audit).await?;
        let (record, storage) = (file.record(), desk.storage.as_ref());
        erase_file(storage, record.workspace_id, &record.storage_key).await;
        Ok(())
    }
}
