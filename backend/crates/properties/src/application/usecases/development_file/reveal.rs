use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::DevelopmentFileDesk;
use crate::application::audit::development_file_event;
use crate::application::ports::RevealLimit;
use crate::application::usecases::document::ADDRESS_LASTS;
use crate::application::usecases::property::READ;

pub struct RevealDevelopmentFileRequest {
    pub development_id: Uuid,
    pub id: Uuid,
}

pub struct RevealDevelopmentFileResponse {
    pub data: String,
}

pub struct RevealDevelopmentFileUseCase {
    desk: DevelopmentFileDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl RevealDevelopmentFileUseCase {
    pub fn new(desk: DevelopmentFileDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevealDevelopmentFileRequest,
    ) -> Result<RevealDevelopmentFileResponse, UseCaseError> {
        actor.require(READ)?;

        self.reveal_limit.reserve_opening(actor).await?;
        let desk = &self.desk;
        let file = desk.find(actor, request.development_id, request.id).await?;
        let key = &file.record().storage_key;
        let url = desk
            .storage
            .presigned_get(actor.workspace_id(), key, ADDRESS_LASTS)
            .await?;
        let audit = development_file_event(actor, AuditAction::Revealed, &file)?;
        desk.file_repository.record_reveal(audit).await?;

        Ok(RevealDevelopmentFileResponse { data: url })
    }
}
