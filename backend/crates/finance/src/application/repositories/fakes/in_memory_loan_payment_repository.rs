use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{InMemoryEntryRepository, InMemoryPositionRepository};
use crate::application::repositories::traits::{
    EntryRepository, LoanChange, LoanPaymentChange, LoanPaymentRepository, PositionRepository,
};
use crate::enterprise::entities::{LoanData, LoanPayment};

pub struct InMemoryLoanPaymentRepository {
    loans: Arc<InMemoryPositionRepository<LoanData>>,
    entries: Arc<InMemoryEntryRepository>,
    payments: Mutex<Vec<(Uuid, LoanPayment)>>,
}

impl InMemoryLoanPaymentRepository {
    pub fn new(
        loans: Arc<InMemoryPositionRepository<LoanData>>,
        entries: Arc<InMemoryEntryRepository>,
    ) -> Self {
        Self {
            loans,
            entries,
            payments: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl LoanPaymentRepository for InMemoryLoanPaymentRepository {
    async fn last(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        loan_id: Uuid,
        limit: u32,
    ) -> Result<Vec<LoanPayment>, UseCaseError> {
        if self
            .loans
            .find(workspace_id, book_id, loan_id)
            .await?
            .is_none()
        {
            return Ok(Vec::new());
        }
        let payments = self.payments.lock().unwrap();
        let mut found: Vec<LoanPayment> = payments
            .iter()
            .filter(|(id, _)| *id == loan_id)
            .map(|(_, payment)| payment.clone())
            .collect();
        found.sort_by_key(|payment| std::cmp::Reverse(payment.number));
        found.truncate(limit.try_into().unwrap());
        Ok(found)
    }

    async fn save(&self, change: &LoanChange) -> Result<(), UseCaseError> {
        self.loans
            .update(&change.before, &change.after, &change.event)
            .await?;
        self.entries.save(&change.batch).await?;
        let mut payments = self.payments.lock().unwrap();
        match &change.payment {
            LoanPaymentChange::Recorded(payment) => {
                payments.push((change.before.id(), payment.clone()));
            }
            LoanPaymentChange::Undone(payment) => payments.retain(|(_, kept)| kept != payment),
        }
        Ok(())
    }
}
