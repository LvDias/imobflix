use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantMember {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub is_owner: bool,
}

#[async_trait]
pub trait AssistantMembers: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<AssistantMember>, UseCaseError>;
}

pub async fn member_of(
    members: &dyn AssistantMembers,
    actor: &Actor,
) -> Result<AssistantMember, UseCaseError> {
    let members = members.list(actor.workspace_id()).await?;
    let mut members = members.into_iter();
    members
        .find(|member| member.user_id == actor.user_id())
        .ok_or(UseCaseError::Forbidden)
}

#[cfg(test)]
pub struct FixedMembers(pub Vec<AssistantMember>);

#[cfg(test)]
#[async_trait]
impl AssistantMembers for FixedMembers {
    async fn list(&self, _: Uuid) -> Result<Vec<AssistantMember>, UseCaseError> {
        Ok(self.0.clone())
    }
}
