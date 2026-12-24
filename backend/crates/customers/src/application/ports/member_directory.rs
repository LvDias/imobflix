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

    /// The days of the rule this person accepted last, not the ones the agency has now.
    async fn accepted_hold_days(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<Option<i64>, UseCaseError>;
}
