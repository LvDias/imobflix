use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, FilePreview, UseCaseError};
use uuid::Uuid;

use super::DocumentDesk;
use crate::application::audit::document_event;
use crate::application::ports::RevealLimit;
use crate::application::usecases::property::require_documents;

pub struct PreviewDocumentRequest {
    pub property_id: Uuid,
    pub id: Uuid,
}

pub struct PreviewDocumentResponse {
    pub data: FilePreview,
}

pub struct PreviewDocumentUseCase {
    desk: DocumentDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl PreviewDocumentUseCase {
    pub fn new(desk: DocumentDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewDocumentRequest,
    ) -> Result<PreviewDocumentResponse, UseCaseError> {
        require_documents(actor)?;

        self.reveal_limit.reserve_preview(actor).await?;
        let document = self
            .desk
            .document(actor, request.property_id, request.id)
            .await?;
        let key = &document.record().storage_key;
        let opened = self
            .desk
            .storage
            .open(actor.workspace_id(), key)
            .await?
            .ok_or(UseCaseError::NotFound("property document"))?;
        let audit = document_event(actor, AuditAction::Previewed, &document)?;
        self.desk.document_repository.record_reveal(audit).await?;

        Ok(PreviewDocumentResponse {
            data: FilePreview {
                file_type: document.record().file_type,
                file: opened,
            },
        })
    }
}
