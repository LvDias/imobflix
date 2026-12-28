use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{ConfirmedImport, ImportedEntry};

pub struct ImportUndoing<'a> {
    pub import: &'a ConfirmedImport,
    pub entries: &'a [ImportedEntry],
    pub batch: &'a EntryBatch,
    pub event: &'a OutboxEvent,
}

/// The import is recorded by `StatementImportRepository::confirm`, in its own transaction.
#[async_trait]
pub trait ConfirmedImportRepository: Send + Sync {
    /// Newest first, and how many there are.
    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<ConfirmedImport>, u64), UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<(ConfirmedImport, Vec<ImportedEntry>)>, UseCaseError>;

    /// `Conflict` when the import or one of its entries is no longer as it was read.
    async fn undo(&self, undoing: &ImportUndoing<'_>) -> Result<(), UseCaseError>;
}
