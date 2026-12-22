use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{AuditRecordFilter, AuditRecordRepository};
use crate::enterprise::entities::AuditRecord;

#[derive(Default)]
pub struct InMemoryAuditRecordRepository {
    records: Mutex<Vec<AuditRecord>>,
}

#[async_trait]
impl AuditRecordRepository for InMemoryAuditRecordRepository {
    async fn insert(&self, record: &AuditRecord) -> Result<AuditRecord, UseCaseError> {
        let mut records = self.records.lock().unwrap();
        if let Some(existing) = records
            .iter()
            .find(|stored| stored.event_id() == record.event_id())
        {
            return Ok(existing.clone());
        }
        records.push(record.clone());
        Ok(record.clone())
    }

    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AuditRecord>, UseCaseError> {
        let records = self.records.lock().unwrap();
        Ok(records
            .iter()
            .find(|record| record.workspace_id() == workspace_id && record.id() == id)
            .cloned())
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        filter: &AuditRecordFilter,
        includes_finance: bool,
        page: PageRequest,
    ) -> Result<(Vec<AuditRecord>, u64), UseCaseError> {
        let records = self.records.lock().unwrap();
        let mut matching: Vec<AuditRecord> = records
            .iter()
            .filter(|record| record.workspace_id() == workspace_id)
            .filter(|record| includes_finance || !record.is_finance())
            .filter(|record| {
                filter
                    .entity
                    .as_deref()
                    .is_none_or(|entity| record.entity() == entity)
            })
            .filter(|record| {
                filter
                    .entity_id
                    .is_none_or(|entity_id| record.entity_id() == entity_id)
            })
            .cloned()
            .collect();
        matching.sort_by(|a, b| {
            b.occurred_at()
                .cmp(&a.occurred_at())
                .then(b.id().cmp(&a.id()))
        });
        let total = matching.len() as u64;
        let data = matching
            .into_iter()
            .skip(page.offset() as usize)
            .take(page.per_page as usize)
            .collect();
        Ok((data, total))
    }
}
