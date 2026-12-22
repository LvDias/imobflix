use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub is_owner: bool,
    pub is_active: bool,
}

#[async_trait]
pub trait MemberDirectory: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError>;
}
