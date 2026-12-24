use assistant::{AssistantMember, AssistantMembers};
use async_trait::async_trait;
use auth::AuthContext;
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub struct AuthAssistantMembers(pub AuthContext);

#[async_trait]
impl AssistantMembers for AuthAssistantMembers {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<AssistantMember>, UseCaseError> {
        let members = self.0.members_with(workspace_id, "member:read").await?;
        Ok(members
            .into_iter()
            .map(|member| AssistantMember {
                id: member.id,
                user_id: member.user_id,
                name: member.name,
                is_owner: member.is_owner,
            })
            .collect())
    }
}
