use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::UsageRecord;
use crate::enterprise::value_objects::UsagePeriod;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageTotals {
    pub published_properties: i64,
    pub received_leads: i64,
}

#[async_trait]
pub trait UsageRecordRepository: Send + Sync {
    async fn insert(&self, record: &UsageRecord) -> Result<UsageRecord, UseCaseError>;

    async fn totals(
        &self,
        workspace_id: Uuid,
        period: UsagePeriod,
    ) -> Result<UsageTotals, UseCaseError>;
}
