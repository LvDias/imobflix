use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

/// Says only that there is something new: never the name of a customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerNoticeEmail {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasureEmail {
    pub to: OwnerNoticeEmail,
    pub contest_until: Date,
}

#[async_trait]
pub trait OwnerNoticeMailer: Send + Sync {
    /// NotFound: the person was removed, or is no longer in the account.
    async fn send(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError>;
    /// Somebody asked to erase a customer of this broker, and the days to contest are running.
    async fn send_erasure(&self, email: &ErasureEmail) -> Result<(), UseCaseError>;
}
