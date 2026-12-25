use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::PricedPlan;
use crate::enterprise::value_objects::Availability;

pub struct SetFloorPlanAvailabilityRequest {
    /// Of the development and of the floor plan.
    pub ids: (Uuid, Uuid),
    pub version: i64,
    pub availability: Availability,
}

pub struct SetFloorPlanAvailabilityResponse {
    pub data: PricedPlan,
}

pub struct SetFloorPlanAvailabilityUseCase {
    desk: DevelopmentDesk,
}

impl SetFloorPlanAvailabilityUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetFloorPlanAvailabilityRequest,
    ) -> Result<SetFloorPlanAvailabilityResponse, UseCaseError> {
        actor.require(WRITE)?;

        let (_, found) = self.desk.find_floor_plan(actor, request.ids).await?;
        let before = found.floor_plan;
        let today = clock::business_date(clock::now());
        let after = before.checked(request.version, request.availability, today)?;
        let data = self.desk.save_floor_plan(actor, before, after).await?;
        Ok(SetFloorPlanAvailabilityResponse { data })
    }
}
