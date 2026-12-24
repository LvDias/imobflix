use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{Membership, MembershipRepository, UserRepository};
use crate::application::usecases::terms::TermsCheck;
use crate::enterprise::entities::{Member, PendingTerms, TermsNotice, User};

pub struct GetCurrentUserRequest {
    pub active_workspace_id: Option<Uuid>,
}

pub struct GetCurrentUserResponse {
    pub data: User,
    pub active: Option<Member>,
    pub memberships: Vec<Membership>,
    pub pending_terms: Option<PendingTerms>,
    pub terms_notice: Option<TermsNotice>,
}

pub struct GetCurrentUserUseCase {
    user_repository: Arc<dyn UserRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
    terms: TermsCheck,
}

impl GetCurrentUserUseCase {
    pub fn new(
        user_repository: Arc<dyn UserRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
        terms: TermsCheck,
    ) -> Self {
        Self {
            user_repository,
            membership_repository,
            terms,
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
        let pending_terms = self.terms.pending(user.user_id).await?;
        if pending_terms
            .as_ref()
            .is_some_and(|terms| terms.is_outdated)
        {
            return Ok(GetCurrentUserResponse {
                data,
                active: None,
                memberships: Vec::new(),
                pending_terms,
                terms_notice: None,
            });
        }
        let terms_notice = match &pending_terms {
            Some(_) => None,
            None => self.terms.unseen_notice(user.user_id).await?,
        };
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
            pending_terms,
            terms_notice,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryMembershipRepository, InMemoryTermsRepository, InMemoryUserRepository,
    };
    use crate::enterprise::entities::TermsSchedule;

    #[tokio::test]
    async fn a_user_that_no_longer_exists_is_signed_out() {
        let use_case = GetCurrentUserUseCase::new(
            Arc::new(InMemoryUserRepository { users: Vec::new() }),
            Arc::new(InMemoryMembershipRepository {
                members: Vec::new(),
            }),
            TermsCheck {
                schedule: TermsSchedule::default(),
                terms_repository: Arc::new(InMemoryTermsRepository::default()),
            },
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
