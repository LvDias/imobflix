use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, FilePreview, UseCaseError};
use uuid::Uuid;

use super::RentalFileDesk;
use crate::application::audit::rental_file_event;
use crate::application::ports::RevealLimit;
use crate::application::usecases::property::require_documents;

pub struct PreviewRentalFileRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub id: Uuid,
}

pub struct PreviewRentalFileResponse {
    pub data: FilePreview,
}

pub struct PreviewRentalFileUseCase {
    desk: RentalFileDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl PreviewRentalFileUseCase {
    pub fn new(desk: RentalFileDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewRentalFileRequest,
    ) -> Result<PreviewRentalFileResponse, UseCaseError> {
        require_documents(actor)?;

        self.reveal_limit.reserve_preview(actor).await?;
        let ids = [request.property_id, request.rental_id, request.id];
        let file = self.desk.file(actor, ids).await?;
        let key = &file.record().storage_key;
        let opened = self
            .desk
            .storage
            .open(actor.workspace_id(), key)
            .await?
            .ok_or(UseCaseError::NotFound("property rental file"))?;
        let audit = rental_file_event(actor, AuditAction::Previewed, &file)?;
        self.desk
            .rental_file_repository
            .record_reveal(audit)
            .await?;
        Ok(PreviewRentalFileResponse {
            data: FilePreview {
                file_type: file.record().file_type,
                file: opened,
            },
        })
    }
}
