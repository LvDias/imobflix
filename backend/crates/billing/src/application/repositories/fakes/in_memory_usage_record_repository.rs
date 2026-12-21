use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::{UsageRecordRepository, UsageTotals};
use crate::enterprise::entities::UsageRecord;
use crate::enterprise::value_objects::{UsageMetric, UsagePeriod};

#[derive(Default)]
pub struct InMemoryUsageRecordRepository {
    records: Mutex<Vec<UsageRecord>>,
}

#[async_trait]
impl UsageRecordRepository for InMemoryUsageRecordRepository {
    async fn insert(&self, record: &UsageRecord) -> Result<UsageRecord, UseCaseError> {
        let mut records = self.records.lock().unwrap();
        if let Some(existing) = records
            .iter()
            .find(|stored| stored.event_id() == record.event_id())
        {
            return if existing.workspace_id() == record.workspace_id() {
                Ok(existing.clone())
            } else {
                Err(UseCaseError::Conflict(
                    "event_id already used by another workspace".into(),
                ))
            };
        }
        records.push(record.clone());
        Ok(record.clone())
    }

    async fn totals(
        &self,
        workspace_id: Uuid,
        period: UsagePeriod,
    ) -> Result<UsageTotals, UseCaseError> {
        let records = self.records.lock().unwrap();
        let count = |metric: UsageMetric| {
            records
                .iter()
                .filter(|record| {
                    record.workspace_id() == workspace_id
                        && record.period() == period
                        && record.metric() == metric
                })
                .count() as i64
        };
        Ok(UsageTotals {
            published_properties: count(UsageMetric::PublishedProperties),
            received_leads: count(UsageMetric::ReceivedLeads),
        })
    }
}
