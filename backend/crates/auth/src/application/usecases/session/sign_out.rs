use std::sync::Arc;

use shared_kernel::{AuditAction, AuditChanges, Channel, SignedInUser, UseCaseError, clock};

use crate::application::ports::Secrets;
use crate::application::repositories::traits::{MembershipRepository, SessionRepository};
use crate::application::session_audit::session_event;
use crate::application::session_starter::REFRESH_TOKEN;

pub struct SignOutRequest {
    pub user: Option<SignedInUser>,
    pub refresh_token: Option<String>,
}

pub struct SignOutUseCase {
    session_repository: Arc<dyn SessionRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
    secrets: Arc<dyn Secrets>,
}

impl SignOutUseCase {
    pub fn new(
        session_repository: Arc<dyn SessionRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
        secrets: Arc<dyn Secrets>,
    ) -> Self {
        Self {
            session_repository,
            membership_repository,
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
        let event = session_event(
            self.membership_repository.as_ref(),
            Channel::Web,
            AuditAction::Deleted,
            user.user_id,
            user.session_id,
            AuditChanges::new(),
        )
        .await?;
        self.session_repository
            .end(user.user_id, user.session_id, clock::now(), event.as_ref())
            .await?;
        Ok(())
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
    use crate::test_support::secrets;

    #[tokio::test]
    async fn ends_the_session_of_either_token_and_accepts_none() {
        let sessions = Arc::new(InMemorySessionRepository::default());
        let use_case = SignOutUseCase::new(
            sessions.clone(),
            Arc::new(InMemoryMembershipRepository {
                members: Vec::new(),
            }),
            secrets(),
        );
        let mut started = Vec::new();
        for token in ["a", "b", "c"] {
            let session = Session::new(Uuid::now_v7(), Device::default(), clock::now());
            let hash = secrets().hash(REFRESH_TOKEN, token);
            sessions.start(&session, &hash, "", None).await.unwrap();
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
