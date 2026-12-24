use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::TermsAcceptance;

#[async_trait]
pub trait TermsRepository: Send + Sync {
    async fn accepted_versions(&self, user_id: Uuid) -> Result<Vec<String>, UseCaseError>;

    async fn record(
        &self,
        user_id: Uuid,
        version: &str,
        now: OffsetDateTime,
    ) -> Result<TermsAcceptance, UseCaseError>;

    async fn seen_notices(&self, user_id: Uuid) -> Result<Vec<String>, UseCaseError>;

    async fn record_seen_notice(
        &self,
        user_id: Uuid,
        version: &str,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn list(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<TermsAcceptance>, u64), UseCaseError>;
}
