use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::enterprise::value_objects::RateLimit;

#[derive(Debug, Clone)]
pub struct LimitHit {
    pub limit: RateLimit,
    pub subject_hash: String,
}

#[async_trait]
pub trait RateLimitRepository: Send + Sync {
    async fn admit_all(&self, hits: &[LimitHit], now: OffsetDateTime)
    -> Result<bool, UseCaseError>;

    async fn release_all(&self, hits: &[LimitHit], at: OffsetDateTime) -> Result<(), UseCaseError>;
}
