use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use uuid::Uuid;

use crate::application::repositories::traits::{MembershipRepository, SessionRepository};
use crate::enterprise::entities::Member;

pub struct SwitchWorkspaceRequest {
    pub workspace_id: Uuid,
}

#[derive(Debug)]
pub struct SwitchWorkspaceResponse {
    pub data: Member,
}

pub struct SwitchWorkspaceUseCase {
    session_repository: Arc<dyn SessionRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
}

impl SwitchWorkspaceUseCase {
    pub fn new(
        session_repository: Arc<dyn SessionRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
    ) -> Self {
        Self {
            session_repository,
            membership_repository,
        }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: SwitchWorkspaceRequest,
    ) -> Result<SwitchWorkspaceResponse, UseCaseError> {
        let data = self
            .membership_repository
            .find(request.workspace_id, user.user_id)
            .await?
            .ok_or(UseCaseError::NotFound("workspace"))?
            .member;
        if !self
            .session_repository
            .switch_workspace(user, request.workspace_id, clock::now())
            .await?
        {
            return Err(UseCaseError::NotFound("workspace"));
        }
        Ok(SwitchWorkspaceResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryMembershipRepository, InMemorySessionRepository,
    };
    use crate::enterprise::entities::{ActiveAccount, MemberData, Session};
    use crate::enterprise::value_objects::{Device, Role, WorkspaceKind};
    use crate::test_support::person_event;

    #[tokio::test]
    async fn only_an_account_of_the_person_becomes_active_and_only_in_that_session() {
        let ana = Uuid::now_v7();
        let member = |user_id| {
            Member::new(MemberData {
                workspace_id: Uuid::now_v7(),
                workspace_kind: WorkspaceKind::Individual,
                user_id,
                role: Role::Broker,
                finance_granted: false,
            })
            .unwrap()
        };
        let (a, b, stranger) = (member(ana), member(ana), member(Uuid::now_v7()));
        let sessions = Arc::new(InMemorySessionRepository::default());
        let mut users = Vec::new();
        for token in ["phone", "laptop"] {
            let session = Session::new(ana, Device::default(), clock::now());
            sessions
                .start(&session, token, "", &person_event(session.user_id()))
                .await
                .unwrap();
            users.push(SignedInUser {
                user_id: ana,
                session_id: session.id(),
            });
        }
        let members = vec![a.clone(), b.clone(), stranger.clone()];
        for member in &members {
            sessions.join(member.clone());
        }
        let use_case = SwitchWorkspaceUseCase::new(
            sessions.clone(),
            Arc::new(InMemoryMembershipRepository { members }),
        );
        let switch = async |workspace_id| {
            use_case
                .handle(&users[0], SwitchWorkspaceRequest { workspace_id })
                .await
        };
        let active = async |user| {
            sessions
                .active_account(user, clock::now())
                .await
                .unwrap()
                .unwrap()
        };

        assert_eq!(active(&users[0]).await, ActiveAccount::ChoiceRequired);
        assert_eq!(switch(b.workspace_id()).await.unwrap().data, b);
        for workspace_id in [stranger.workspace_id(), Uuid::now_v7()] {
            let refused = switch(workspace_id).await.unwrap_err();
            assert_eq!(refused.status().as_u16(), 404);
        }
        assert_eq!(active(&users[0]).await, ActiveAccount::Chosen(b));
        assert_eq!(active(&users[1]).await, ActiveAccount::ChoiceRequired);
    }
}
