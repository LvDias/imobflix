use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{UnitDesk, UnitView};
use crate::application::usecases::property::READ;

pub struct GetUnitRequest {
    /// Of the development and of the unit.
    pub ids: (Uuid, Uuid),
}

pub struct GetUnitResponse {
    pub data: UnitView,
}

pub struct GetUnitUseCase {
    desk: UnitDesk,
}

impl GetUnitUseCase {
    pub fn new(desk: UnitDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetUnitRequest,
    ) -> Result<GetUnitResponse, UseCaseError> {
        actor.require(READ)?;

        let data = self.desk.find(actor, request.ids).await?;
        Ok(GetUnitResponse { data })
    }
}
