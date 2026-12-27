use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Entry, RentalFee};
use crate::enterprise::value_objects::{Amount, RentalFeeStatus};

/// By ids only, as the event brings it.
#[derive(Debug, Clone, Copy)]
pub struct RentalFeeSource {
    pub workspace_id: Uuid,
    pub record_id: Uuid,
    pub rental_id: Uuid,
    pub property_id: Uuid,
}

pub struct RentalFeeChange<'a> {
    pub before: &'a RentalFee,
    pub after: &'a RentalFee,
    pub batch: &'a EntryBatch,
    pub action: Option<&'a Action>,
    pub event: Option<&'a OutboxEvent>,
}

#[async_trait]
pub trait RentalFeeRepository: Send + Sync {
    /// One for each record, worth nothing until it is reconciled. Again, it does nothing.
    async fn create(&self, source: &RentalFeeSource) -> Result<(), UseCaseError>;

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<RentalFee>, UseCaseError>;

    async fn find_by_record(
        &self,
        workspace_id: Uuid,
        record_id: Uuid,
    ) -> Result<Option<RentalFee>, UseCaseError>;

    /// The answered ones of a rental whose money may be in the finance: without the ones of a removed book.
    async fn confirmed_of_rental(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Vec<RentalFee>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        status: RentalFeeStatus,
        page: PageRequest,
    ) -> Result<Vec<RentalFee>, UseCaseError>;

    async fn counts(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<(RentalFeeStatus, u64)>, UseCaseError>;

    /// The day of the entry of each one, by its id, while the entry is in the book.
    async fn entry_dates(
        &self,
        workspace_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, Date)>, UseCaseError>;

    /// The entries of these reviews that still count, in any book.
    async fn live_entries(
        &self,
        workspace_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError>;

    /// The incomes of one book with this amount that are of no transfer nor of another rental fee, unless it is of
    /// this rental and is worth nothing by now: its record was removed, and may have been recorded again.
    async fn income_like(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        rental_id: Uuid,
        amount: Amount,
        days: (Date, Date),
    ) -> Result<Vec<Entry>, UseCaseError>;

    async fn save(&self, change: &RentalFeeChange<'_>) -> Result<(), UseCaseError>;
}
