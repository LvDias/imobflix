use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// The current password of who is signed in. A wrong one counts as a failed sign-in.
#[async_trait]
pub trait PasswordCheck: Send + Sync {
    async fn check(
        &self,
        user_id: Uuid,
        password: &str,
        ip_subject: &str,
    ) -> Result<(), UseCaseError>;
}
