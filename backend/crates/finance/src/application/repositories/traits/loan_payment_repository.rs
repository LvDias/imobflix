use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Loan, LoanPayment};

pub enum LoanPaymentChange {
    Recorded(LoanPayment),
    Undone(LoanPayment),
}

pub struct LoanChange {
    pub before: Loan,
    pub after: Loan,
    pub payment: LoanPaymentChange,
    pub batch: EntryBatch,
    pub event: OutboxEvent,
}

#[async_trait]
pub trait LoanPaymentRepository: Send + Sync {
    async fn last(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        loan_id: Uuid,
        limit: u32,
    ) -> Result<Vec<LoanPayment>, UseCaseError>;

    async fn save(&self, change: &LoanChange) -> Result<(), UseCaseError>;
}
