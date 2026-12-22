use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub scope: &'static str,
    pub max: usize,
    pub window: Duration,
}

#[async_trait]
pub trait Limits: Send + Sync {
    async fn reserve(&self, limits: &[(Limit, &str)]) -> Result<(), UseCaseError>;
}
