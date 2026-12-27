use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::WaitingTerm;

/// Someone who left and was not told yet about every customer who waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untold {
    pub user_id: Uuid,
    /// The same while the notice says the same. The provider delivers a repeated one once, and
    /// refuses another text under it for a day.
    pub email_id: Uuid,
    /// All of them, also the ones without documents and the ones told before.
    pub customers: i64,
    /// Properties of theirs wait too.
    pub has_properties: bool,
    /// When the last of them left the agency.
    pub last_left_at: OffsetDateTime,
}

#[async_trait]
pub trait DepartureNoticeRepository: Send + Sync {
    async fn untold(&self) -> Result<Vec<Untold>, UseCaseError>;

    /// Of the documents that wait for this person, in every departure. Who was not copied yet counts too.
    async fn terms_of(&self, user_id: Uuid) -> Result<Vec<WaitingTerm>, UseCaseError>;

    /// False when it is not time to try again, or another server is sending it.
    async fn claim(&self, user_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError>;

    /// Up to the last customer counted: who left while the e-mail went out is told in the next round.
    async fn told(&self, user_id: Uuid, last_left_at: OffsetDateTime) -> Result<(), UseCaseError>;
}
