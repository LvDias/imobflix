use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{FloorPlanData, PricedPlan};

pub struct UpdateFloorPlanRequest {
    /// Of the development and of the floor plan.
    pub ids: (Uuid, Uuid),
    pub version: i64,
    pub data: FloorPlanData,
}

pub struct UpdateFloorPlanResponse {
    pub data: PricedPlan,
}

pub struct UpdateFloorPlanUseCase {
    desk: DevelopmentDesk,
}

impl UpdateFloorPlanUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateFloorPlanRequest,
    ) -> Result<UpdateFloorPlanResponse, UseCaseError> {
        actor.require(WRITE)?;

        let (_, found) = self.desk.find_floor_plan(actor, request.ids).await?;
        let today = clock::business_date(clock::now());
        let before = found.floor_plan.clone();
        let after = before.changed(request.version, request.data, today)?;
        let data = if after.data() == before.data() {
            found
        } else {
            self.desk.save_floor_plan(actor, before, after).await?
        };
        Ok(UpdateFloorPlanResponse { data })
    }
}
