use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{BookCatalog, Entry};

#[async_trait]
pub trait EntryRepository: Send + Sync {
    async fn catalog(&self, workspace_id: Uuid, book_id: Uuid)
    -> Result<BookCatalog, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError>;

    async fn create(&self, batch: &EntryBatch, action: &Action) -> Result<Vec<Uuid>, UseCaseError>;

    async fn save(&self, batch: &EntryBatch) -> Result<(), UseCaseError>;
}
