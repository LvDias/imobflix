use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::calculation::away_from_requests;
use crate::application::usecases::position::{PositionDesk, PositionDetails};
use crate::enterprise::entities::{CardDebtData, PayoffPlan, sort_by_payoff_order};

pub struct ListCardDebtsRequest {
    pub book_id: Uuid,
}

pub struct ListCardDebtsResponse {
    pub data: Vec<PositionDetails<CardDebtData>>,
    pub plan: PayoffPlan,
    pub total: i64,
}

pub struct ListCardDebtsUseCase {
    desk: PositionDesk<CardDebtData>,
}

impl ListCardDebtsUseCase {
    pub fn new(desk: PositionDesk<CardDebtData>) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCardDebtsRequest,
    ) -> Result<ListCardDebtsResponse, UseCaseError> {
        let mut debts = self.desk.list(actor, request.book_id).await?;
        let (debts, plan) = away_from_requests(move || {
            sort_by_payoff_order(&mut debts);
            let plan = PayoffPlan::new(&debts, 0);
            (debts, plan)
        })
        .await?;
        Ok(ListCardDebtsResponse {
            plan,
            total: debts.iter().map(|debt| debt.data().balance.cents()).sum(),
            data: self.desk.details(actor, request.book_id, debts).await?,
        })
    }
}
