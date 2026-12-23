use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// Says only that there is something new: never the name of a customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerNoticeEmail {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
}

#[async_trait]
pub trait OwnerNoticeMailer: Send + Sync {
    /// NotFound: the person is no longer in the account.
    async fn send(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError>;
    /// Somebody asked to erase a customer of this broker, and the days to contest are running.
    async fn send_erasure(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError>;
}
