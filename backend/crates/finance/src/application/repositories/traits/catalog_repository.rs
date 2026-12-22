use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::Date;

use crate::application::catalog_data::CatalogData;
use crate::enterprise::entities::BookRecord;

#[async_trait]
pub trait CatalogRepository<D: CatalogData>: Send + Sync {
    async fn create(&self, record: &BookRecord<D>, event: &OutboxEvent)
    -> Result<(), UseCaseError>;

    async fn update(
        &self,
        before: &BookRecord<D>,
        after: &BookRecord<D>,
        today: Date,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(&self, record: &BookRecord<D>, event: &OutboxEvent)
    -> Result<(), UseCaseError>;
}
