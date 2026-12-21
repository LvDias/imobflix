use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::MembershipRepository;
use crate::enterprise::entities::Member;

pub struct InMemoryMembershipRepository {
    pub members: Vec<Member>,
}

#[async_trait]
impl MembershipRepository for InMemoryMembershipRepository {
    async fn find_by_user_id(&self, user_id: Uuid) -> Result<Option<Member>, UseCaseError> {
        Ok(self
            .members
            .iter()
            .find(|member| member.user_id() == user_id)
            .cloned())
    }
}
