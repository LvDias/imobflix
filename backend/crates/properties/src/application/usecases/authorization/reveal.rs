use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::AuthorizationDesk;
use crate::application::audit::authorization_event;
use crate::application::ports::RevealLimit;
use crate::application::usecases::document::ADDRESS_LASTS;
use crate::application::usecases::property::require_documents;

pub struct RevealAuthorizationFileRequest {
    pub property_id: Uuid,
    pub id: Uuid,
}

pub struct RevealAuthorizationFileResponse {
    pub data: String,
}

pub struct RevealAuthorizationFileUseCase {
    desk: AuthorizationDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl RevealAuthorizationFileUseCase {
    pub fn new(desk: AuthorizationDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevealAuthorizationFileRequest,
    ) -> Result<RevealAuthorizationFileResponse, UseCaseError> {
        require_documents(actor)?;

        self.reveal_limit.reserve_opening(actor).await?;
        let view = self.desk.view(actor, request.property_id, request.id);
        let authorization = view.await?.authorization;
        let file = authorization.record().file.as_ref();
        let file = file.ok_or(UseCaseError::NotFound("property authorization"))?;
        let url = self
            .desk
            .storage
            .presigned_get(actor.workspace_id(), &file.storage_key, ADDRESS_LASTS)
            .await?;
        let audit = authorization_event(actor, AuditAction::Revealed, &authorization, &[])?;
        let repository = &self.desk.authorization_repository;
        repository.record_reveal(audit).await?;

        Ok(RevealAuthorizationFileResponse { data: url })
    }
}
