use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{Membership, MembershipRepository, UserRepository};
use crate::application::usecases::terms::TermsCheck;
use crate::enterprise::entities::{Member, PendingTerms, TermsNotice, User};
use crate::enterprise::value_objects::{Role, WorkspaceKind};

pub struct GetCurrentUserRequest {
    pub active_workspace_id: Option<Uuid>,
}

pub struct PendingAcceptance {
    pub terms: PendingTerms,
    pub active_workspace_id: Option<Uuid>,
    pub owns_an_account: bool,
    /// Only once it is required: the id and the name of each one.
    pub agencies_to_leave: Vec<(Uuid, String)>,
    /// Where the customers of who leaves go.
    pub own_account_name: Option<String>,
}

pub struct GetCurrentUserResponse {
    pub data: User,
    pub active: Option<Member>,
    pub memberships: Vec<Membership>,
    pub pending_terms: Option<PendingAcceptance>,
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
        let memberships = self.membership_repository.list(user.user_id).await?;
        let active = memberships
            .iter()
            .map(|membership| &membership.member)
            .find(|member| Some(member.workspace_id()) == request.active_workspace_id)
            .cloned();
        if let Some(terms) = pending_terms {
            let is_outdated = terms.is_outdated;
            let owns_an_account = memberships
                .iter()
                .any(|membership| membership.member.role() == Role::Owner);
            let agencies_to_leave: Vec<(Uuid, String)> = memberships
                .iter()
                .filter(|of| is_outdated && !of.is_suspended)
                .filter(|of| of.workspace_kind == WorkspaceKind::Agency)
                .filter(|of| of.member.role() != Role::Owner)
                .map(|of| (of.member.workspace_id(), of.workspace_name.clone()))
                .collect();
            let own_account_name = memberships
                .iter()
                .filter(|_| !agencies_to_leave.is_empty())
                .filter(|of| of.workspace_kind == WorkspaceKind::Individual)
                .find(|of| of.member.role() == Role::Owner)
                .map(|of| of.workspace_name.clone());
            let pending_terms = Some(PendingAcceptance {
                terms,
                active_workspace_id: active
                    .as_ref()
                    .filter(|_| is_outdated)
                    .map(Member::workspace_id),
                owns_an_account: is_outdated && owns_an_account,
                agencies_to_leave,
                own_account_name,
            });
            return Ok(GetCurrentUserResponse {
                data,
                active: active.filter(|_| !is_outdated),
                memberships: if is_outdated { Vec::new() } else { memberships },
                pending_terms,
                terms_notice: None,
            });
        }
        let terms_notice = self.terms.unseen_notice(user.user_id).await?;
        Ok(GetCurrentUserResponse {
            data,
            active,
            memberships,
            pending_terms: None,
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
