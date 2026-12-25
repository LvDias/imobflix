use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, PropertyDetails, WRITE, can_manage};
use crate::application::audit;
use crate::application::repositories::traits::PropertyChange;
use crate::enterprise::value_objects::HistoryKind;

pub struct RestorePropertyRequest {
    pub id: Uuid,
}

pub struct RestorePropertyResponse {
    pub data: PropertyDetails,
}

pub struct RestorePropertyUseCase {
    desk: PropertyDesk,
}

impl RestorePropertyUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RestorePropertyRequest,
    ) -> Result<RestorePropertyResponse, UseCaseError> {
        actor.require(WRITE)?;

        let member_id = self.desk.member_id(actor).await?;
        let before = self
            .desk
            .property_repository
            .find_removed(actor.workspace_id(), request.id)
            .await?
            .filter(|property| can_manage(actor, member_id, property))
            .ok_or(UseCaseError::NotFound("property"))?;
        let after = before.touched(before.record().version)?;
        let changes = AuditChanges::new().value("restored", true);
        let audit = audit::property_event(actor, AuditAction::Updated, &after, changes)?;
        let change = PropertyChange {
            kind: HistoryKind::Restored,
            member_id,
            before,
            after,
            audit,
        };
        self.desk.property_repository.save(actor, change).await?;
        let data = self.desk.details(actor, request.id).await?;
        Ok(RestorePropertyResponse { data })
    }
}
