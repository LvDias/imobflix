#![allow(
    dead_code,
    reason = "part B2 of the CRECI check asks `require`; this line leaves with it"
)]

use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};

/// Whether somebody is of our team. It never comes from a role of an account.
#[async_trait]
pub trait PlatformAccess: Send + Sync {
    /// The gate asks it before anything of the area runs. `false`, and an error, are the same 404.
    async fn is_member(&self, user: &SignedInUser) -> Result<bool, UseCaseError>;

    /// The first line of every use case behind the entry. In this order: not of the team, `NotFound("route")`;
    /// the two steps off or set up again since we added the person, `TwoFactorRequired`; without a valid entry
    /// of this same session, `PlatformEntryRequired`.
    async fn require(&self, user: &SignedInUser) -> Result<(), UseCaseError>;
}
