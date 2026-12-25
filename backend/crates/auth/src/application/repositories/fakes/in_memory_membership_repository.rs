use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::{Membership, MembershipRepository};
use crate::enterprise::entities::Member;
use crate::enterprise::value_objects::WorkspaceKind;

pub struct InMemoryMembershipRepository {
    pub members: Vec<Member>,
}

#[async_trait]
impl MembershipRepository for InMemoryMembershipRepository {
    async fn list(&self, user_id: Uuid) -> Result<Vec<Membership>, UseCaseError> {
        Ok(self
            .members
            .iter()
            .filter(|member| member.user_id() == user_id)
            .map(|member| Membership {
                member: member.clone(),
                workspace_name: "Conta Inventada".into(),
                workspace_kind: WorkspaceKind::Individual,
                is_suspended: false,
            })
            .collect())
    }
}
