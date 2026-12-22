use std::sync::Arc;

use async_trait::async_trait;
use auth::{RateLimit, RateLimiter};
use customers::{Limit, Limits};
use shared_kernel::{UseCaseError, clock};

pub struct AuthLimiter(pub Arc<RateLimiter>);

#[async_trait]
impl Limits for AuthLimiter {
    async fn reserve(&self, limits: &[(Limit, &str)]) -> Result<(), UseCaseError> {
        let limits: Vec<(RateLimit, &str)> = limits
            .iter()
            .map(|(limit, subject)| {
                (
                    RateLimit::rolling(limit.scope, limit.max, limit.window),
                    *subject,
                )
            })
            .collect();
        let _ = self.0.reserve(&limits, clock::now()).await?;
        Ok(())
    }
}
