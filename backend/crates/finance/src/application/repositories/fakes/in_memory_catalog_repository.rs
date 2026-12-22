use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::Date;

use crate::application::catalog_data::CatalogData;
use crate::application::repositories::traits::CatalogRepository;
use crate::enterprise::entities::BookRecord;

pub struct InMemoryCatalogRepository<D> {
    written: Mutex<Vec<(BookRecord<D>, OutboxEvent)>>,
}

impl<D> Default for InMemoryCatalogRepository<D> {
    fn default() -> Self {
        Self {
            written: Mutex::new(Vec::new()),
        }
    }
}

impl<D: CatalogData> InMemoryCatalogRepository<D> {
    pub fn written(&self) -> Vec<(BookRecord<D>, OutboxEvent)> {
        self.written.lock().unwrap().clone()
    }

    fn write(&self, record: &BookRecord<D>, event: &OutboxEvent) {
        let mut written = self.written.lock().unwrap();
        written.push((record.clone(), event.clone()));
    }
}

#[async_trait]
impl<D: CatalogData> CatalogRepository<D> for InMemoryCatalogRepository<D> {
    async fn create(
        &self,
        record: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.write(record, event);
        Ok(())
    }

    async fn update(
        &self,
        _before: &BookRecord<D>,
        after: &BookRecord<D>,
        _today: Date,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.write(after, event);
        Ok(())
    }

    async fn remove(
        &self,
        record: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.write(record, event);
        Ok(())
    }
}
