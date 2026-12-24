use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{ADDRESS_LASTS, DocumentDesk};
use crate::application::audit::document_event;
use crate::application::ports::RevealLimit;
use crate::application::usecases::property::require_documents;

pub struct RevealDocumentRequest {
    pub property_id: Uuid,
    pub id: Uuid,
}

pub struct RevealDocumentResponse {
    pub data: String,
}

pub struct RevealDocumentUseCase {
    desk: DocumentDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl RevealDocumentUseCase {
    pub fn new(desk: DocumentDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevealDocumentRequest,
    ) -> Result<RevealDocumentResponse, UseCaseError> {
        require_documents(actor)?;

        self.reveal_limit.reserve_opening(actor).await?;
        let document = self
            .desk
            .document(actor, request.property_id, request.id)
            .await?;
        let key = &document.record().storage_key;
        let url = self
            .desk
            .storage
            .presigned_get(actor.workspace_id(), key, ADDRESS_LASTS)
            .await?;
        let audit = document_event(actor, AuditAction::Revealed, &document)?;
        self.desk.document_repository.record_reveal(audit).await?;

        Ok(RevealDocumentResponse { data: url })
    }
}
