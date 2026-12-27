use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::ports::SiteLeadEmail;

#[async_trait]
pub trait SiteLeadNoticeRepository: Send + Sync {
    /// The ones with something to tell and no attempt after `quiet_since`. Each one counts as an attempt at `now`,
    /// so another API does not take it.
    async fn claim(
        &self,
        quiet_since: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<Vec<SiteLeadEmail>, UseCaseError>;

    /// What arrived after the attempt goes on waiting.
    async fn told(&self, email: &SiteLeadEmail) -> Result<(), UseCaseError>;
}
