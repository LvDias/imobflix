use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::Member;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    pub member: Member,
    pub workspace_name: String,
}

#[async_trait]
pub trait MembershipRepository: Send + Sync {
    async fn list(&self, user_id: Uuid) -> Result<Vec<Membership>, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Member>, UseCaseError> {
        Ok(self
            .list(user_id)
            .await?
            .into_iter()
            .map(|membership| membership.member)
            .find(|member| member.workspace_id() == workspace_id))
    }

    async fn find_only(&self, user_id: Uuid) -> Result<Option<Member>, UseCaseError> {
        let mut memberships = self.list(user_id).await?;
        let only = memberships.pop().filter(|_| memberships.is_empty());
        Ok(only.map(|membership| membership.member))
    }
}
