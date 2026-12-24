use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// Only the owner of the account can turn this on, and only for their own conversations.
#[async_trait]
pub trait PersonalBooksInChat: Send + Sync {
    async fn is_on(&self, workspace_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;
}
