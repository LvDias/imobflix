use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use uuid::Uuid;

use crate::application::repositories::traits::SessionRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind, Session};

pub struct EndSessionRequest {
    pub id: Uuid,
}

pub struct EndSessionResponse {
    pub data: Session,
}

pub struct EndSessionUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl EndSessionUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: EndSessionRequest,
    ) -> Result<EndSessionResponse, UseCaseError> {
        let now = clock::now();
        let event = PersonEvent::new(
            PersonEventKind::SessionEnded,
            user.user_id,
            Some(request.id),
            now,
        );
        let session = self
            .session_repository
            .end(user.user_id, request.id, now, &event)
            .await?
            .ok_or(UseCaseError::NotFound("session"))?;
        Ok(EndSessionResponse { data: session })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemorySessionRepository;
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
    async fn ends_an_own_session_once_and_never_one_of_another_user() {
        let sessions = Arc::new(InMemorySessionRepository::default());
        let ana = start(&sessions, Uuid::now_v7()).await;
        let bia = start(&sessions, Uuid::now_v7()).await;
        let use_case = EndSessionUseCase::new(sessions.clone());
        let end = async |id| use_case.handle(&ana, EndSessionRequest { id }).await;

        assert_eq!(end(ana.session_id).await.unwrap().data.id(), ana.session_id);
        for id in [ana.session_id, bia.session_id] {
            assert!(matches!(
                end(id).await.err(),
                Some(UseCaseError::NotFound("session"))
            ));
        }
        assert_eq!(sessions.active().len(), 1);
        let ended = &sessions.events()[2..];
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].kind, PersonEventKind::SessionEnded);
        assert_eq!(ended[0].session_id, Some(ana.session_id));
    }
}
