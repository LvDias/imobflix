use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::LoanDesk;
use crate::enterprise::entities::LoanPayment;

const SHOWN: u32 = 5;

pub struct ListLoanPaymentsRequest {
    pub book_id: Uuid,
    pub loan_id: Uuid,
}

pub struct ListLoanPaymentsResponse {
    pub data: Vec<LoanPayment>,
}

pub struct ListLoanPaymentsUseCase {
    desk: LoanDesk,
}

impl ListLoanPaymentsUseCase {
    pub fn new(desk: LoanDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListLoanPaymentsRequest,
    ) -> Result<ListLoanPaymentsResponse, UseCaseError> {
        let positions = &self.desk.positions;
        let loan = positions
            .find(actor, request.book_id, request.loan_id)
            .await?;
        let payments = self
            .desk
            .payment_repository
            .last(actor.workspace_id(), loan.book_id(), loan.id(), SHOWN)
            .await?;
        Ok(ListLoanPaymentsResponse { data: payments })
    }
}
