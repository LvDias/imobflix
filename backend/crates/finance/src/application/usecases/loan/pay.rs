use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::LoanDesk;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::LoanPaymentChange;
use crate::enterprise::entities::Loan;
use crate::enterprise::value_objects::Amount;

pub struct PayLoanRequest {
    pub book_id: Uuid,
    pub loan_id: Uuid,
    pub number: u16,
    pub category_id: Uuid,
    pub date: Date,
    pub amount: Amount,
}

pub struct PayLoanResponse {
    pub data: Loan,
}

pub struct PayLoanUseCase {
    desk: LoanDesk,
}

impl PayLoanUseCase {
    pub fn new(desk: LoanDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PayLoanRequest,
    ) -> Result<PayLoanResponse, UseCaseError> {
        actor.require_change()?;
        let positions = &self.desk.positions;
        let before = positions
            .find(actor, request.book_id, request.loan_id)
            .await?;
        let catalog = positions
            .entry_repository
            .catalog(actor.workspace_id(), before.book_id())
            .await?;
        let (after, payment, entry) = before.paid(
            &catalog,
            request.number,
            request.category_id,
            request.date,
            request.amount,
        )?;
        let batch = EntryBatch::new(actor).create([entry]);
        let payment = LoanPaymentChange::Recorded(payment);
        self.desk
            .save(actor, before, &after, payment, batch)
            .await?;
        Ok(PayLoanResponse { data: after })
    }
}
