use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::Entry;
use crate::enterprise::value_objects::EntryGroup;

pub const SUGGESTION_DAYS: u16 = 5;
pub const SUGGESTIONS_MAX: u16 = 20;

pub struct TransferWrite<'a> {
    pub id: Uuid,
    pub known_entries: Vec<Uuid>,
    pub batch: &'a EntryBatch,
    pub action: Option<&'a Action>,
}

pub struct ReconciliationFilter {
    pub book_id: Uuid,
    pub first_day: Date,
    pub last_day: Date,
    pub is_paired: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconciliationTotal {
    pub group: EntryGroup,
    pub is_paired: bool,
    pub count: u64,
    pub cents: i64,
}

#[derive(Debug)]
pub struct ReconciliationPage {
    pub entries: Vec<Entry>,
    pub totals: Vec<ReconciliationTotal>,
}

#[async_trait]
pub trait TransferRepository: Send + Sync {
    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError>;

    async fn entries_of(
        &self,
        workspace_id: Uuid,
        transfer_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError>;

    async fn write(&self, write: &TransferWrite<'_>) -> Result<Uuid, UseCaseError>;

    async fn reconciliation(
        &self,
        workspace_id: Uuid,
        filter: &ReconciliationFilter,
        page: PageRequest,
    ) -> Result<ReconciliationPage, UseCaseError>;

    async fn suggestions(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        entry_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, Entry)>, UseCaseError>;
}
