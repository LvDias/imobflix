use std::sync::Arc;

use shared_kernel::UseCaseError;

use crate::application::entry_batch::EntryBatch;
use crate::application::ports::RentalFeeDirectory;
use crate::application::repositories::traits::{
    RentalFeeChange, RentalFeeRepository, RentalFeeSource,
};

pub struct ReconcileRentalFeeRequest {
    pub source: RentalFeeSource,
    /// False when the record only changed: one from before the reviews were on never enters by itself.
    pub is_new: bool,
}

/// What an event of the rentals does. It only looks at the record as it is now, so a repeated or a late event does
/// no harm. It never changes an entry.
pub struct ReconcileRentalFeeUseCase {
    rental_fee_repository: Arc<dyn RentalFeeRepository>,
    rentals: Arc<dyn RentalFeeDirectory>,
}

impl ReconcileRentalFeeUseCase {
    pub fn new(
        rental_fee_repository: Arc<dyn RentalFeeRepository>,
        rentals: Arc<dyn RentalFeeDirectory>,
    ) -> Self {
        Self {
            rental_fee_repository,
            rentals,
        }
    }

    pub async fn handle(&self, request: ReconcileRentalFeeRequest) -> Result<(), UseCaseError> {
        let (source, repository) = (request.source, &self.rental_fee_repository);
        let (workspace_id, record_id) = (source.workspace_id, source.record_id);
        if request.is_new {
            repository.create(&source).await?;
        }
        let Some(before) = repository.find_by_record(workspace_id, record_id).await? else {
            return Ok(());
        };
        let earned = self.rentals.earned(workspace_id, &[record_id]).await?;
        let worth_cents = earned.iter().map(|earned| earned.amount_cents).sum();
        repository
            .save(&RentalFeeChange {
                before: &before,
                after: &before.reconciled(worth_cents),
                batch: &EntryBatch::from_event(workspace_id),
                action: None,
                event: None,
            })
            .await
    }
}
