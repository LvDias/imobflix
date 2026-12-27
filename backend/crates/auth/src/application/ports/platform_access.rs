use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};

/// Whether somebody is of our team. It never comes from a role of an account.
#[async_trait]
pub trait PlatformAccess: Send + Sync {
    /// The gate asks it before anything of the area runs. `false`, and an error, are the same 404.
    async fn is_member(&self, user: &SignedInUser) -> Result<bool, UseCaseError>;

    /// The router asks it before every route but the ones of the entry. In this order: not of the team, `NotFound("route")`;
    /// the two steps off or set up again since we added the person, `TwoFactorRequired`; without a valid entry
    /// of this same session, `PlatformEntryRequired`. One from before `added_at` is not valid: whoever was removed
    /// and is put back enters again.
    async fn require(&self, user: &SignedInUser) -> Result<(), UseCaseError>;
}
