use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::position_data::PositionData;
use crate::enterprise::entities::BookRecord;

#[async_trait]
pub trait PositionRepository<D: PositionData>: Send + Sync {
    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<BookRecord<D>>, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BookRecord<D>>, UseCaseError>;

    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError>;

    async fn create(
        &self,
        record: &BookRecord<D>,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError>;

    async fn update(
        &self,
        before: &BookRecord<D>,
        after: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(&self, record: &BookRecord<D>, event: &OutboxEvent)
    -> Result<(), UseCaseError>;
}
