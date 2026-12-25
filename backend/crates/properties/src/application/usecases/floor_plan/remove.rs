use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use crate::application::audit::floor_plan_event;
use crate::application::repositories::traits::FloorPlanChange;
use crate::application::usecases::development::{DevelopmentDesk, can_manage};
use crate::application::usecases::photo::erase_files;
use crate::application::usecases::property::WRITE;
use crate::enterprise::value_objects::DevelopmentEventKind;

pub struct RemoveFloorPlanRequest {
    /// Of the development and of the floor plan.
    pub ids: (Uuid, Uuid),
    pub version: i64,
}

pub struct RemoveFloorPlanUseCase {
    desk: DevelopmentDesk,
}

impl RemoveFloorPlanUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveFloorPlanRequest,
    ) -> Result<(), UseCaseError> {
        actor.require(WRITE)?;

        let (development, found) = self.desk.find_floor_plan(actor, request.ids).await?;
        let member_id = self.desk.property_desk.member_id(actor).await?;
        if !can_manage(actor, member_id, &development) {
            return Err(UseCaseError::Forbidden);
        }
        let before = found.floor_plan;
        let after = before.touched(request.version)?;
        let changes = AuditChanges::new();
        let change = FloorPlanChange {
            kind: DevelopmentEventKind::FloorPlanRemoved,
            member_id,
            audit: floor_plan_event(actor, AuditAction::Deleted, &after, changes)?,
            before,
            after,
        };
        let photos = self.desk.floor_plan_repository.save(change).await?;
        for photo in &photos {
            erase_files(self.desk.storage.as_ref(), photo).await;
        }
        Ok(())
    }
}
