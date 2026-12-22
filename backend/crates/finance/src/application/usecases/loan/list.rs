use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::LoanDesk;
use crate::application::calculation::away_from_requests;
use crate::enterprise::entities::Loan;

pub struct ListLoansRequest {
    pub book_id: Uuid,
}

pub struct ListedLoan {
    pub loan: Loan,
    pub outstanding: i64,
}

pub struct ListLoansResponse {
    pub data: Vec<ListedLoan>,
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
        let data = away_from_requests(move || {
            loans
                .into_iter()
                .map(|loan| ListedLoan {
                    outstanding: loan.outstanding(),
                    loan,
                })
                .collect::<Vec<_>>()
        })
        .await?;
        Ok(ListLoansResponse {
            total: data.iter().map(|listed| listed.outstanding).sum(),
            data,
        })
    }
}
