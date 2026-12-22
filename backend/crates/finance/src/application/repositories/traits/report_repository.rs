use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{BookResults, OpeningBalance};

#[async_trait]
pub trait ReportRepository: Send + Sync {
    async fn results(&self, workspace_id: Uuid, book_id: Uuid)
    -> Result<BookResults, UseCaseError>;

    async fn create_opening(
        &self,
        opening: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update_opening(
        &self,
        before: &OpeningBalance,
        after: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove_opening(
        &self,
        opening: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
