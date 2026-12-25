use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{DevelopmentDesk, DevelopmentDetails, WRITE, can_manage};
use crate::application::audit::development_event;
use crate::application::repositories::traits::DevelopmentChange;
use crate::enterprise::value_objects::DevelopmentEventKind;

pub struct RestoreDevelopmentRequest {
    pub id: Uuid,
}

pub struct RestoreDevelopmentResponse {
    pub data: DevelopmentDetails,
}

pub struct RestoreDevelopmentUseCase {
    desk: DevelopmentDesk,
}

impl RestoreDevelopmentUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RestoreDevelopmentRequest,
    ) -> Result<RestoreDevelopmentResponse, UseCaseError> {
        actor.require(WRITE)?;

        let member_id = self.desk.property_desk.member_id(actor).await?;
        let before = self
            .desk
            .development_repository
            .find_removed(actor.workspace_id(), request.id)
            .await?
            .filter(|development| can_manage(actor, member_id, development))
            .ok_or(UseCaseError::NotFound("development"))?;
        let after = before.touched(before.record().version)?;
        let changes = AuditChanges::new().value("restored", true);
        let change = DevelopmentChange {
            kind: DevelopmentEventKind::Restored,
            member_id,
            audit: development_event(actor, AuditAction::Updated, &after, changes)?,
            before,
            after,
        };
        self.desk.development_repository.save(change).await?;
        let data = self.desk.details(actor, request.id).await?;
        Ok(RestoreDevelopmentResponse { data })
    }
}
