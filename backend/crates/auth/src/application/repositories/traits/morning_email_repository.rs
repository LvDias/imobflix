use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::PersonEvent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedMorningEmail {
    pub user_id: Uuid,
    /// The same in every attempt of one day, so that the provider delivers one.
    pub email_id: Uuid,
    pub to: String,
}

#[async_trait]
pub trait MorningEmailRepository: Send + Sync {
    async fn is_on(&self, user_id: Uuid) -> Result<bool, UseCaseError>;

    /// The first e-mail is of the day after `event`. It writes nothing when it already was as asked.
    async fn turn(&self, is_on: bool, event: &PersonEvent) -> Result<(), UseCaseError>;

    async fn claim(&self, now: OffsetDateTime)
    -> Result<Option<ClaimedMorningEmail>, UseCaseError>;

    async fn finish(
        &self,
        claimed: &ClaimedMorningEmail,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;
}
