use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{Membership, MembershipRepository, UserRepository};
use crate::enterprise::entities::{Member, User};

pub struct GetCurrentUserRequest {
    pub active_workspace_id: Option<Uuid>,
}

pub struct GetCurrentUserResponse {
    pub data: User,
    pub active: Option<Member>,
    pub memberships: Vec<Membership>,
}

pub struct GetCurrentUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
}

impl GetCurrentUserUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
    ) -> Self {
        Self {
            user_repository,
            membership_repository,
        }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: GetCurrentUserRequest,
    ) -> Result<GetCurrentUserResponse, UseCaseError> {
        let data = self
            .user_repository
            .find_by_id(user.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        let memberships = self.membership_repository.list(user.user_id).await?;
        let active = memberships
            .iter()
            .map(|membership| &membership.member)
            .find(|member| Some(member.workspace_id()) == request.active_workspace_id)
            .cloned();
        Ok(GetCurrentUserResponse {
            data,
            active,
            memberships,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryMembershipRepository, InMemoryUserRepository,
    };

    #[tokio::test]
    async fn a_user_that_no_longer_exists_is_signed_out() {
        let use_case = GetCurrentUserUseCase::new(
            Arc::new(InMemoryUserRepository { users: Vec::new() }),
            Arc::new(InMemoryMembershipRepository {
                members: Vec::new(),
            }),
        );
        let user = SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };

        let request = GetCurrentUserRequest {
            active_workspace_id: None,
        };
        let refused = use_case.handle(&user, request).await;

        assert!(matches!(refused.err(), Some(UseCaseError::Unauthorized)));
    }
}
