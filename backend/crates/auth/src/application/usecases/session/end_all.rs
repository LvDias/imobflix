use std::sync::Arc;

use shared_kernel::{AuditAction, AuditChanges, Channel, SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::{MembershipRepository, SessionRepository};
use crate::application::session_audit::session_event;

pub struct EndAllSessionsUseCase {
    session_repository: Arc<dyn SessionRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
}

impl EndAllSessionsUseCase {
    pub fn new(
        session_repository: Arc<dyn SessionRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
    ) -> Self {
        Self {
            session_repository,
            membership_repository,
        }
    }

    pub async fn handle(&self, user: &SignedInUser) -> Result<(), UseCaseError> {
        let event = session_event(
            self.membership_repository.as_ref(),
            Channel::Web,
            AuditAction::Deleted,
            user.user_id,
            user.session_id,
            AuditChanges::new().value("scope", "all"),
        )
        .await?;
        self.session_repository
            .end_all(user.user_id, clock::now(), event.as_ref())
            .await
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryMembershipRepository, InMemorySessionRepository,
    };
    use crate::enterprise::entities::Session;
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
    async fn ends_every_session_of_the_user_including_the_current_one() {
        let sessions = Arc::new(InMemorySessionRepository::default());
        let ana = start(&sessions, Uuid::now_v7()).await;
        start(&sessions, ana.user_id).await;
        let bia = start(&sessions, Uuid::now_v7()).await;

        EndAllSessionsUseCase::new(
            sessions.clone(),
            Arc::new(InMemoryMembershipRepository {
                members: Vec::new(),
            }),
        )
        .handle(&ana)
        .await
        .unwrap();

        let left: Vec<Uuid> = sessions.active().iter().map(Session::id).collect();
        assert_eq!(left, [bia.session_id]);
    }
}
