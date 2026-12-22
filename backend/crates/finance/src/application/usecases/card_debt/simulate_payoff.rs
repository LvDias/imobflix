use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::calculation::away_from_requests;
use crate::application::usecases::position::PositionDesk;
use crate::enterprise::entities::{CardDebtData, PayoffPlan, Saving};
use crate::enterprise::value_objects::Amount;

pub struct SimulatePayoffRequest {
    pub book_id: Uuid,
    pub extra: i64,
}

pub struct PayoffSimulation {
    pub without_extra: PayoffPlan,
    pub with_extra: PayoffPlan,
    pub saving: Option<Saving>,
}

pub struct SimulatePayoffResponse {
    pub data: PayoffSimulation,
}

pub struct SimulatePayoffUseCase {
    desk: PositionDesk<CardDebtData>,
}

impl SimulatePayoffUseCase {
    pub fn new(desk: PositionDesk<CardDebtData>) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SimulatePayoffRequest,
    ) -> Result<SimulatePayoffResponse, UseCaseError> {
        let debts = self.desk.list(actor, request.book_id).await?;
        if !(0..=Amount::MAX_CENTS).contains(&request.extra) {
            return Err(UseCaseError::validation(
                "extra",
                "Informe um valor de zero até o limite.",
            ));
        }
        let (without_extra, with_extra) = away_from_requests(move || {
            (
                PayoffPlan::new(&debts, 0),
                PayoffPlan::new(&debts, request.extra),
            )
        })
        .await?;
        Ok(SimulatePayoffResponse {
            data: PayoffSimulation {
                saving: with_extra.saving_over(&without_extra),
                without_extra,
                with_extra,
            },
        })
    }
}
