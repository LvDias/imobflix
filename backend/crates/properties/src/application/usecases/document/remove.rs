use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{DocumentDesk, erase_file};
use crate::application::audit::document_event;
use crate::application::usecases::property::{WRITE, require_documents};

pub struct RemoveDocumentRequest {
    pub property_id: Uuid,
    pub id: Uuid,
}

pub struct RemoveDocumentUseCase {
    desk: DocumentDesk,
}

impl RemoveDocumentUseCase {
    pub fn new(desk: DocumentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveDocumentRequest,
    ) -> Result<(), UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let (property_id, workspace_id) = (request.property_id, actor.workspace_id());
        let writer = self.desk.property_desk.writer(actor, property_id).await?;
        let document = self
            .desk
            .find(workspace_id, property_id, request.id)
            .await?;
        let audit = document_event(actor, AuditAction::Deleted, &document)?;
        self.desk
            .document_repository
            .remove(&writer, &document, audit)
            .await?;
        let record = document.record();
        let storage = self.desk.storage.as_ref();
        erase_file(storage, record.workspace_id, &record.storage_key).await;
        Ok(())
    }
}
