use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{RegistryNumberDesk, require_documents};
use crate::application::audit;
use crate::application::ports::RevealLimit;

pub struct RevealRegistryNumberRequest {
    pub id: Uuid,
}

pub struct RevealRegistryNumberResponse {
    pub data: String,
}

pub struct RevealRegistryNumberUseCase {
    desk: RegistryNumberDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl RevealRegistryNumberUseCase {
    pub fn new(desk: RegistryNumberDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevealRegistryNumberRequest,
    ) -> Result<RevealRegistryNumberResponse, UseCaseError> {
        require_documents(actor)?;

        self.reveal_limit.reserve(actor).await?;
        let property = self
            .desk
            .property_desk
            .find(actor, request.id)
            .await?
            .property;
        let repository = &self.desk.registry_number_repository;
        let number = repository
            .find(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("registry number"))?;
        let changes = AuditChanges::new().value("field", "registry_number");
        let audit = audit::property_event(actor, AuditAction::Revealed, &property, changes)?;
        repository.record_reveal(audit).await?;

        Ok(RevealRegistryNumberResponse {
            data: number.as_str().into(),
        })
    }
}
