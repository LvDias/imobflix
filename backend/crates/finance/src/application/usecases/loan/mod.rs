pub mod list;
pub mod list_payments;
pub mod pay;
pub mod undo_payment;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::audit::{self, FinanceEntity};
use crate::application::entry_batch::EntryBatch;
use crate::application::position_data::audit_fields;
use crate::application::repositories::traits::{
    LoanChange, LoanPaymentChange, LoanPaymentRepository,
};
use crate::application::usecases::position::PositionDesk;
use crate::enterprise::entities::{Loan, LoanData};

#[derive(Clone)]
pub struct LoanDesk {
    pub positions: PositionDesk<LoanData>,
    pub payment_repository: Arc<dyn LoanPaymentRepository>,
}

impl LoanDesk {
    async fn save(
        &self,
        actor: &Actor,
        before: Loan,
        after: &Loan,
        payment: LoanPaymentChange,
        batch: EntryBatch,
    ) -> Result<(), UseCaseError> {
        let event = audit::updated(
            actor,
            FinanceEntity::Loan,
            before.id(),
            audit_fields(&before),
            audit_fields(after),
        )?;
        let change = LoanChange {
            before,
            after: after.clone(),
            payment,
            batch,
            event,
        };
        self.payment_repository.save(&change).await
    }
}

#[cfg(test)]
mod tests;
