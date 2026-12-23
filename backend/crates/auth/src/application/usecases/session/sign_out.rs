use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::ports::Secrets;
use crate::application::repositories::traits::SessionRepository;
use crate::application::session_starter::REFRESH_TOKEN;
use crate::enterprise::entities::{PersonEvent, PersonEventKind};

pub struct SignOutRequest {
    pub user: Option<SignedInUser>,
    pub refresh_token: Option<String>,
}

pub struct SignOutUseCase {
    session_repository: Arc<dyn SessionRepository>,
    secrets: Arc<dyn Secrets>,
}

impl SignOutUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>, secrets: Arc<dyn Secrets>) -> Self {
        Self {
            session_repository,
            secrets,
        }
    }

    pub async fn handle(&self, request: SignOutRequest) -> Result<(), UseCaseError> {
        let user = match (request.user, request.refresh_token) {
            (Some(user), _) => Some(user),
            (None, Some(token)) => {
                self.session_repository
                    .find_by_refresh_token(&self.secrets.hash(REFRESH_TOKEN, &token))
                    .await?
            }
            (None, None) => None,
        };
        let Some(user) = user else {
            return Ok(());
        };
        let now = clock::now();
        let event = PersonEvent::by(&user, PersonEventKind::SessionEnded, now);
        self.session_repository
            .end(user.user_id, user.session_id, now, &event)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemorySessionRepository;
    use crate::enterprise::entities::Session;
    use crate::enterprise::value_objects::Device;
    use crate::test_support::{person_event, secrets};

    #[tokio::test]
    async fn ends_the_session_of_either_token_and_accepts_none() {
        let sessions = Arc::new(InMemorySessionRepository::default());
        let use_case = SignOutUseCase::new(sessions.clone(), secrets());
        let mut started = Vec::new();
        for token in ["a", "b", "c"] {
            let session = Session::new(Uuid::now_v7(), Device::default(), clock::now());
            let hash = secrets().hash(REFRESH_TOKEN, token);
            sessions
                .start(&session, &hash, "", &person_event(session.user_id()))
                .await
                .unwrap();
            started.push(session);
        }
        let user = SignedInUser {
            user_id: started[0].user_id(),
            session_id: started[0].id(),
        };

        for (user, refresh_token) in [
            (Some(user), None),
            (None, Some("b")),
            (None, Some("unknown")),
            (None, None),
        ] {
            let refresh_token = refresh_token.map(str::to_string);
            use_case
                .handle(SignOutRequest {
                    user,
                    refresh_token,
                })
                .await
                .unwrap();
        }

        assert_eq!(sessions.active(), [started.remove(2)]);
    }
}
