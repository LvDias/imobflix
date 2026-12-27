use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, FilePreview, UseCaseError};
use uuid::Uuid;

use super::DevelopmentFileDesk;
use crate::application::audit::development_file_event;
use crate::application::ports::RevealLimit;
use crate::application::usecases::property::READ;

pub struct PreviewDevelopmentFileRequest {
    pub development_id: Uuid,
    pub id: Uuid,
}

pub struct PreviewDevelopmentFileResponse {
    pub data: FilePreview,
}

pub struct PreviewDevelopmentFileUseCase {
    desk: DevelopmentFileDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl PreviewDevelopmentFileUseCase {
    pub fn new(desk: DevelopmentFileDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewDevelopmentFileRequest,
    ) -> Result<PreviewDevelopmentFileResponse, UseCaseError> {
        actor.require(READ)?;

        self.reveal_limit.reserve_preview(actor).await?;
        let desk = &self.desk;
        let file = desk.find(actor, request.development_id, request.id).await?;
        let opened = desk
            .storage
            .open(actor.workspace_id(), &file.record().storage_key)
            .await?
            .ok_or(UseCaseError::NotFound("development file"))?;
        let audit = development_file_event(actor, AuditAction::Previewed, &file)?;
        desk.file_repository.record_reveal(audit).await?;

        Ok(PreviewDevelopmentFileResponse {
            data: FilePreview {
                file_type: file.record().file_type,
                file: opened,
            },
        })
    }
}
