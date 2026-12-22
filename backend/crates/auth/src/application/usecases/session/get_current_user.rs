use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};

use crate::application::repositories::traits::{MembershipRepository, UserRepository};
use crate::enterprise::entities::{Member, User};

pub struct GetCurrentUserResponse {
    pub data: User,
    pub member: Option<Member>,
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
    ) -> Result<GetCurrentUserResponse, UseCaseError> {
        let data = self
            .user_repository
            .find_by_id(user.user_id)
            .await?
            .ok_or(UseCaseError::Unauthorized)?;
        let member = self
            .membership_repository
            .find_by_user_id(user.user_id)
            .await?;
        Ok(GetCurrentUserResponse { data, member })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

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

        let refused = use_case.handle(&user).await;

        assert!(matches!(refused.err(), Some(UseCaseError::Unauthorized)));
    }
}
