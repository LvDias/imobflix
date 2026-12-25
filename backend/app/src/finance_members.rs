use async_trait::async_trait;
use auth::AuthContext;
use finance::{FinanceMember, FinanceMembers};
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub struct AuthFinanceMembers(pub AuthContext);

#[async_trait]
impl FinanceMembers for AuthFinanceMembers {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<FinanceMember>, UseCaseError> {
        let members = self.0.members_with(workspace_id, "finance:access").await?;
        Ok(members
            .into_iter()
            .map(|member| FinanceMember {
                id: member.id,
                user_id: member.user_id,
                name: member.name,
                is_owner: member.is_owner,
                is_person_removed: member.is_person_removed,
            })
            .collect())
    }
}
