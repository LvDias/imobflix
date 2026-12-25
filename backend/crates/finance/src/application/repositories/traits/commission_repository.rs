use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Commission, Entry};
use crate::enterprise::value_objects::CommissionStatus;

#[derive(Debug, Clone, Copy)]
pub struct DealReopening {
    pub workspace_id: Uuid,
    pub deal_id: Uuid,
    pub closing_id: Uuid,
    pub reopened_at: OffsetDateTime,
}

pub struct CommissionChange<'a> {
    pub before: &'a Commission,
    pub after: &'a Commission,
    pub batch: &'a EntryBatch,
    pub action: Option<&'a Action>,
    pub event: Option<&'a OutboxEvent>,
}

#[async_trait]
pub trait CommissionRepository: Send + Sync {
    async fn create(&self, commission: &Commission) -> Result<(), UseCaseError>;

    async fn keep_early_reopening(&self, reopening: &DealReopening) -> Result<bool, UseCaseError>;

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Commission>, UseCaseError>;

    async fn find_by_closing(
        &self,
        workspace_id: Uuid,
        closing_id: Uuid,
    ) -> Result<Option<Commission>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        statuses: &[CommissionStatus],
        page: PageRequest,
    ) -> Result<Vec<Commission>, UseCaseError>;

    async fn counts(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<(CommissionStatus, u64)>, UseCaseError>;

    /// Also after the issue was marked as resolved, while money of that commission stays in the book.
    async fn deals_with_issue(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        deal_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;

    async fn entries_of(
        &self,
        workspace_id: Uuid,
        commission_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError>;

    /// The entries of one book that may be the money of a commission (`Entry::may_be_a_commission`).
    async fn income_like(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        cents: &[i64],
        days: (Date, Date),
    ) -> Result<Vec<Entry>, UseCaseError>;

    async fn save(&self, change: &CommissionChange<'_>) -> Result<(), UseCaseError>;
}
