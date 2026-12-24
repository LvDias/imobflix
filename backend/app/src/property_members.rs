use async_trait::async_trait;
use auth::AuthContext;
use properties::{Member, MemberDirectory};
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub struct AuthPropertyMembers(pub AuthContext);

#[async_trait]
impl MemberDirectory for AuthPropertyMembers {
    async fn list_active(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        let members = self.0.members_with(workspace_id, "member:read").await?;
        let members = members.into_iter().map(|member| Member {
            id: member.id,
            user_id: member.user_id,
            name: member.name,
        });
        Ok(members.collect())
    }
}
