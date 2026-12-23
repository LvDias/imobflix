use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::SessionRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind};

pub struct EndAllSessionsUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl EndAllSessionsUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(&self, user: &SignedInUser) -> Result<(), UseCaseError> {
        let now = clock::now();
        let event = PersonEvent::by(user, PersonEventKind::AllSessionsEnded, now);
        self.session_repository
            .end_all(user.user_id, now, &event)
            .await
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemorySessionRepository;
    use crate::enterprise::entities::Session;
    use crate::enterprise::value_objects::Device;
    use crate::test_support::person_event;

    async fn start(sessions: &InMemorySessionRepository, user_id: Uuid) -> SignedInUser {
        let session = Session::new(user_id, Device::default(), clock::now());
        let hash = session.id().to_string();
        sessions
            .start(&session, &hash, "", &person_event(session.user_id()))
            .await
            .unwrap();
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

        EndAllSessionsUseCase::new(sessions.clone())
            .handle(&ana)
            .await
            .unwrap();

        let left: Vec<Uuid> = sessions.active().iter().map(Session::id).collect();
        assert_eq!(left, [bia.session_id]);
    }
}
