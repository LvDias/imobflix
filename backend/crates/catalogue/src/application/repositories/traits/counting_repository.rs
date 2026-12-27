use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::switches::ReadingLimits;

/// What an account was shown and opened (criterion 31). Each count is made before the answer leaves, and one that would
/// pass a number is refused whole, with nothing of it kept.
#[async_trait]
pub trait CountingRepository: Send + Sync {
    /// One page of the list, with the offers of others that it shows.
    async fn count_page(
        &self,
        workspace_id: Uuid,
        offer_ids: &[Uuid],
        limits: &ReadingLimits,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// The same offer again, in the same day, counts nothing.
    async fn count_opening(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        offer_id: Uuid,
        limits: &ReadingLimits,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn was_shown(
        &self,
        workspace_id: Uuid,
        offer_id: Uuid,
        since: Date,
    ) -> Result<bool, UseCaseError>;

    async fn was_opened(
        &self,
        workspace_id: Uuid,
        offer_id: Uuid,
        since: Date,
    ) -> Result<bool, UseCaseError>;

    /// What passed the days of criterion 32, of every account: only the cleanup calls it.
    async fn erase_old(&self, today: Date) -> Result<(), UseCaseError>;
}
