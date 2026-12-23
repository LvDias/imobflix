use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Budget, CategorySpending};
use crate::enterprise::value_objects::Month;

#[async_trait]
pub trait BudgetRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid, book_id: Uuid) -> Result<Vec<Budget>, UseCaseError>;

    async fn spending(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        month: Month,
    ) -> Result<Vec<CategorySpending>, UseCaseError>;

    async fn create(&self, budget: &Budget, event: &OutboxEvent) -> Result<(), UseCaseError>;

    async fn define_again(
        &self,
        before: &Budget,
        after: &Budget,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        before: &Budget,
        after: &Budget,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
