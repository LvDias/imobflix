use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::ChecklistItem;

#[async_trait]
pub trait ChecklistRepository: Send + Sync {
    async fn list(
        &self,
        scope: Scope,
        deal_id: Uuid,
    ) -> Result<Option<Vec<ChecklistItem>>, UseCaseError>;

    async fn register(
        &self,
        scope: Scope,
        item: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        before: &ChecklistItem,
        after: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        scope: Scope,
        item: &ChecklistItem,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
