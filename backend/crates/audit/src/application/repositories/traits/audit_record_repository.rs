use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::AuditRecord;

#[derive(Debug, Clone, Default)]
pub struct AuditRecordFilter {
    pub entity: Option<String>,
    pub entity_id: Option<Uuid>,
}

#[async_trait]
pub trait AuditRecordRepository: Send + Sync {
    async fn insert(&self, record: &AuditRecord) -> Result<AuditRecord, UseCaseError>;

    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AuditRecord>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        filter: &AuditRecordFilter,
        includes_finance: bool,
        page: PageRequest,
    ) -> Result<(Vec<AuditRecord>, u64), UseCaseError>;
}
