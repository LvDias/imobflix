pub mod add;
pub mod remove;
pub mod set_availability;
pub mod update;

use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use uuid::Uuid;

use super::development::DevelopmentDesk;
use crate::application::audit::floor_plan_event;
use crate::application::repositories::traits::FloorPlanChange;
use crate::enterprise::entities::{FloorPlan, PricedPlan};
use crate::enterprise::value_objects::DevelopmentEventKind;

impl DevelopmentDesk {
    async fn save_floor_plan(
        &self,
        actor: &Actor,
        before: FloorPlan,
        after: FloorPlan,
    ) -> Result<PricedPlan, UseCaseError> {
        let record = after.record();
        let ids: (Uuid, Uuid) = (record.development_id, record.id);
        let changed = before.data().changed_fields(after.data());
        let changes = changed
            .iter()
            .fold(AuditChanges::new(), |changes, field| changes.changed(field));
        let change = FloorPlanChange {
            kind: DevelopmentEventKind::FloorPlanChanged,
            member_id: self.property_desk.member_id(actor).await?,
            today: clock::business_date(clock::now()),
            audit: floor_plan_event(actor, AuditAction::Updated, &after, changes)?,
            before,
            after,
        };
        self.floor_plan_repository.save(change).await?;
        Ok(self.find_floor_plan(actor, ids).await?.1)
    }
}
