use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};
use time::OffsetDateTime;

use crate::application::identity::ConfirmedIdentity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformStanding {
    /// The two steps are on, and are still the ones the person had when we added them.
    pub has_two_factor: bool,
    /// None without a valid entry in this session.
    pub entered_until: Option<OffsetDateTime>,
}

#[async_trait]
pub trait PlatformEntryRepository: Send + Sync {
    /// None: not of the team.
    async fn standing(
        &self,
        user: &SignedInUser,
        now: OffsetDateTime,
    ) -> Result<Option<PlatformStanding>, UseCaseError>;

    /// Spends the code and writes the entry, both or none. Until when it is valid.
    async fn enter(
        &self,
        identity: &ConfirmedIdentity,
        now: OffsetDateTime,
    ) -> Result<OffsetDateTime, UseCaseError>;
}
