use std::sync::Arc;

use shared_kernel::{AuditAction, AuditChanges, Channel, SignedInUser, UseCaseError, clock};
use uuid::Uuid;

use crate::application::repositories::traits::{MembershipRepository, SessionRepository};
use crate::application::session_audit::session_event;
use crate::enterprise::entities::Session;

pub struct EndSessionRequest {
    pub id: Uuid,
}

pub struct EndSessionResponse {
    pub data: Session,
}

pub struct EndSessionUseCase {
    session_repository: Arc<dyn SessionRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
}

impl EndSessionUseCase {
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
        request: EndSessionRequest,
    ) -> Result<EndSessionResponse, UseCaseError> {
        let event = session_event(
            self.membership_repository.as_ref(),
            Channel::Web,
            AuditAction::Deleted,
            user.user_id,
            request.id,
            AuditChanges::new(),
        )
        .await?;
        let session = self
            .session_repository
            .end(user.user_id, request.id, clock::now(), event.as_ref())
            .await?
            .ok_or(UseCaseError::NotFound("session"))?;
        Ok(EndSessionResponse { data: session })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryMembershipRepository, InMemorySessionRepository,
    };
    use crate::enterprise::value_objects::Device;

    async fn start(sessions: &InMemorySessionRepository, user_id: Uuid) -> SignedInUser {
        let session = Session::new(user_id, Device::default(), clock::now());
        let hash = session.id().to_string();
        sessions.start(&session, &hash, "", None).await.unwrap();
        SignedInUser {
            user_id,
            session_id: session.id(),
        }
    }

    #[tokio::test]
    async fn ends_an_own_session_once_and_never_one_of_another_user() {
        let sessions = Arc::new(InMemorySessionRepository::default());
        let ana = start(&sessions, Uuid::now_v7()).await;
        let bia = start(&sessions, Uuid::now_v7()).await;
        let use_case = EndSessionUseCase::new(
            sessions.clone(),
            Arc::new(InMemoryMembershipRepository {
                members: Vec::new(),
            }),
        );
        let end = async |id| use_case.handle(&ana, EndSessionRequest { id }).await;

        assert_eq!(end(ana.session_id).await.unwrap().data.id(), ana.session_id);
        for id in [ana.session_id, bia.session_id] {
            assert!(matches!(
                end(id).await.err(),
                Some(UseCaseError::NotFound("session"))
            ));
        }
        assert_eq!(sessions.active().len(), 1);
    }
}
