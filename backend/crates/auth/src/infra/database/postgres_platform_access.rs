use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};
use sqlx::PgPool;

use crate::application::ports::PlatformAccess;

/// Nobody is of the team until part B1 reads `auth.platform_members` and `auth.platform_entries` here, with
/// `entered_until` for the entry.
pub struct PostgresPlatformAccess;

impl PostgresPlatformAccess {
    pub fn new(_: PgPool) -> Self {
        Self
    }
}

#[async_trait]
impl PlatformAccess for PostgresPlatformAccess {
    async fn is_member(&self, _: &SignedInUser) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn require(&self, _: &SignedInUser) -> Result<(), UseCaseError> {
        Err(UseCaseError::NotFound("route"))
    }
}
