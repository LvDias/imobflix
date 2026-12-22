use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::ChecklistItem;

#[async_trait]
pub trait ChecklistRepository: Send + Sync {
    async fn list(
        &self,
        workspace_id: Uuid,
        deal_id: Uuid,
    ) -> Result<Option<Vec<ChecklistItem>>, UseCaseError>;

    async fn register(
        &self,
        item: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        before: &ChecklistItem,
        after: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(&self, item: &ChecklistItem, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
