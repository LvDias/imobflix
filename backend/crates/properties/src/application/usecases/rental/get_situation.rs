use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::RentalDesk;
use crate::application::usecases::property::READ;

pub struct GetRentalSituationRequest {
    pub property_id: Uuid,
}

/// Of the rental in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RentalSituation {
    pub starts_on: Date,
    pub ends_on: Option<Date>,
}

pub struct GetRentalSituationResponse {
    pub data: Option<RentalSituation>,
}

pub struct GetRentalSituationUseCase {
    desk: RentalDesk,
}

impl GetRentalSituationUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    /// All that `property:read` alone may know of a rental, besides the notices of its end.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetRentalSituationRequest,
    ) -> Result<GetRentalSituationResponse, UseCaseError> {
        actor.require(READ)?;

        let id = request.property_id;
        self.desk.property_desk.find(actor, id).await?;
        let repository = &self.desk.rental_repository;
        let in_force = repository.find_in_force(actor.workspace_id(), id).await?;
        let data = in_force.map(|rental| RentalSituation {
            starts_on: rental.record().terms.starts_on,
            ends_on: rental.record().terms.ends_on,
        });
        Ok(GetRentalSituationResponse { data })
    }
}
