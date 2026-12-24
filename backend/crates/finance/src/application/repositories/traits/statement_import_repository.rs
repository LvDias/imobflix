use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{ImportedLine, StatementHistory, StatementImport};

pub const OPEN_PREVIEWS_MAX: u16 = 30;

pub struct StatementConfirmation<'a> {
    pub statement: &'a StatementImport,
    pub known_history: &'a StatementHistory,
    pub batch: &'a EntryBatch,
    pub imported: &'a [ImportedLine],
    pub action: &'a Action,
    pub event: &'a OutboxEvent,
    pub now: OffsetDateTime,
}

#[async_trait]
pub trait StatementImportRepository: Send + Sync {
    async fn full_until(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<OffsetDateTime>, UseCaseError>;

    async fn create(
        &self,
        statement: &StatementImport,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<StatementImport>, UseCaseError>;

    async fn history(&self, statement: &StatementImport) -> Result<StatementHistory, UseCaseError>;

    async fn confirm(
        &self,
        confirmation: &StatementConfirmation<'_>,
    ) -> Result<Vec<Uuid>, UseCaseError>;

    async fn clean_up(&self, now: OffsetDateTime) -> Result<(), UseCaseError>;
}
