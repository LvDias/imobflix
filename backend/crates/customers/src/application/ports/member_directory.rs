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
    pub is_in_agency: bool,
    pub sees_all_customers: bool,
}

#[async_trait]
pub trait MemberDirectory: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError>;

    async fn public_name(&self, workspace_id: Uuid) -> Result<Option<String>, UseCaseError>;
}
