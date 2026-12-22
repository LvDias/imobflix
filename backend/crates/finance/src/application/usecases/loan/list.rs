use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::LoanDesk;
use crate::enterprise::entities::Loan;

pub struct ListLoansRequest {
    pub book_id: Uuid,
}

pub struct ListLoansResponse {
    pub data: Vec<Loan>,
    pub total: i64,
}

pub struct ListLoansUseCase {
    desk: LoanDesk,
}

impl ListLoansUseCase {
    pub fn new(desk: LoanDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListLoansRequest,
    ) -> Result<ListLoansResponse, UseCaseError> {
        let loans = self.desk.positions.list(actor, request.book_id).await?;
        Ok(ListLoansResponse {
            total: loans.iter().map(Loan::outstanding).sum(),
            data: loans,
        })
    }
}
