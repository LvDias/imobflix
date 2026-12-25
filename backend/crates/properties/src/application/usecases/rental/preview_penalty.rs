use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::RentalDesk;
use crate::enterprise::value_objects::rental_math::Penalty;

pub struct PreviewRentalPenaltyRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub ended_on: Date,
    pub agreed_penalty_cents: i64,
}

pub struct PreviewRentalPenaltyResponse {
    pub data: Option<Penalty>,
}

pub struct PreviewRentalPenaltyUseCase {
    desk: RentalDesk,
}

impl PreviewRentalPenaltyUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewRentalPenaltyRequest,
    ) -> Result<PreviewRentalPenaltyResponse, UseCaseError> {
        let found = self
            .desk
            .found(actor, request.property_id, request.id)
            .await?;
        let agreed_cents = request.agreed_penalty_cents;
        let data = found
            .rental
            .penalty(agreed_cents, request.ended_on, found.today)?;
        Ok(PreviewRentalPenaltyResponse { data })
    }
}
