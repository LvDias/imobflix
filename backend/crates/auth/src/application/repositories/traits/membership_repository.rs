use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::Member;
use crate::enterprise::value_objects::WorkspaceKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    pub member: Member,
    pub workspace_name: String,
    pub workspace_kind: WorkspaceKind,
}

#[async_trait]
pub trait MembershipRepository: Send + Sync {
    async fn list(&self, user_id: Uuid) -> Result<Vec<Membership>, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Membership>, UseCaseError> {
        Ok(self
            .list(user_id)
            .await?
            .into_iter()
            .find(|membership| membership.member.workspace_id() == workspace_id))
    }

    async fn find_only(&self, user_id: Uuid) -> Result<Option<Member>, UseCaseError> {
        let mut memberships = self.list(user_id).await?;
        let only = memberships.pop().filter(|_| memberships.is_empty());
        Ok(only.map(|membership| membership.member))
    }
}
