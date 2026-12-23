use std::sync::Arc;

use shared_kernel::{AuditAction, AuditChanges, Channel, UseCaseError, clock};

use crate::application::ports::Secrets;
use crate::application::repositories::traits::{MembershipRepository, Rotation, SessionRepository};
use crate::application::session_audit::session_event;
use crate::application::session_starter::REFRESH_TOKEN;
use crate::enterprise::entities::Session;

pub struct RefreshSessionRequest {
    pub refresh_token: String,
}

pub struct RefreshSessionResponse {
    pub data: Session,
    pub refresh_token: Option<String>,
}

pub struct RefreshSessionUseCase {
    session_repository: Arc<dyn SessionRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
    secrets: Arc<dyn Secrets>,
}

impl RefreshSessionUseCase {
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

    pub async fn handle(
        &self,
        request: RefreshSessionRequest,
    ) -> Result<RefreshSessionResponse, UseCaseError> {
        let now = clock::now();
        let next_token = self.secrets.generate_token()?;
        let rotation = self
            .session_repository
            .rotate(
                &self.secrets.hash(REFRESH_TOKEN, &request.refresh_token),
                &self.secrets.hash(REFRESH_TOKEN, &next_token),
                now,
            )
            .await?;
        match rotation {
            Rotation::Rotated(session) => Ok(RefreshSessionResponse {
                data: session,
                refresh_token: Some(next_token),
            }),
            Rotation::JustReplaced(session) => Ok(RefreshSessionResponse {
                data: session,
                refresh_token: None,
            }),
            Rotation::Reused(session) => {
                tracing::warn!(session_id = %session.id(), "replaced refresh token used again, session ended");
                let event = session_event(
                    self.membership_repository.as_ref(),
                    Channel::System,
                    AuditAction::Deleted,
                    session.user_id(),
                    session.id(),
                    AuditChanges::new().value("reason", "refresh_token_reused"),
                )
                .await?;
                self.session_repository
                    .end(session.user_id(), session.id(), now, event.as_ref())
                    .await?;
                Err(UseCaseError::Unauthorized)
            }
            Rotation::Refused => Err(UseCaseError::Unauthorized),
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryMembershipRepository, InMemorySessionRepository,
    };
    use crate::enterprise::entities::{Member, MemberData};
    use crate::enterprise::value_objects::{Device, Role, WorkspaceKind};
    use crate::test_support::secrets;

    #[tokio::test]
    async fn rotates_tolerates_a_second_tab_and_ends_the_session_on_reuse() {
        let sessions = Arc::new(InMemorySessionRepository::default());
        let session = Session::new(Uuid::now_v7(), Device::default(), clock::now());
        let member = Member::new(MemberData {
            workspace_id: Uuid::now_v7(),
            workspace_kind: WorkspaceKind::Individual,
            user_id: session.user_id(),
            role: Role::Owner,
            finance_granted: false,
        })
        .unwrap();
        let first_hash = secrets().hash(REFRESH_TOKEN, "first");
        sessions
            .start(&session, &first_hash, "", None)
            .await
            .unwrap();
        let use_case = RefreshSessionUseCase::new(
            sessions.clone(),
            Arc::new(InMemoryMembershipRepository {
                members: vec![member],
            }),
            secrets(),
        );
        let refresh = async |token: &str| {
            use_case
                .handle(RefreshSessionRequest {
                    refresh_token: token.into(),
                })
                .await
        };

        let second = refresh("first").await.unwrap().refresh_token.unwrap();
        assert!(refresh("first").await.unwrap().refresh_token.is_none());
        let third = refresh(&second).await.unwrap().refresh_token.unwrap();
        assert!(sessions.events().is_empty());
        sessions.age_replaced_tokens();

        for token in ["first", &third, "unknown"] {
            let refused = refresh(token).await;
            assert!(matches!(refused.err(), Some(UseCaseError::Unauthorized)));
        }
        assert!(sessions.active().is_empty());
        assert_eq!(sessions.events().len(), 1);
    }
}
