use std::sync::Arc;

use shared_kernel::{AuditAction, AuditChanges, Channel, UseCaseError};
use time::OffsetDateTime;

use crate::application::ports::{HashPurpose, Secrets};
use crate::application::repositories::traits::{MembershipRepository, SessionRepository};
use crate::application::session_audit::session_event;
use crate::enterprise::entities::{Session, User};
use crate::enterprise::value_objects::Device;

pub const REFRESH_TOKEN: HashPurpose<'static> = HashPurpose::Token("refresh");

pub struct StartedSession {
    pub session: Session,
    pub refresh_token: String,
}

pub struct SessionStarter {
    session_repository: Arc<dyn SessionRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
    secrets: Arc<dyn Secrets>,
}

impl SessionStarter {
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

    pub async fn start(
        &self,
        user: &User,
        device: Device,
        now: OffsetDateTime,
    ) -> Result<StartedSession, UseCaseError> {
        let session = Session::new(user.id(), device, now);
        let refresh_token = self.secrets.generate_token()?;
        let event = session_event(
            self.membership_repository.as_ref(),
            Channel::Web,
            AuditAction::Created,
            user.id(),
            session.id(),
            AuditChanges::new().value("device", session.device().name.as_deref()),
        )
        .await?;
        let started = self
            .session_repository
            .start(
                &session,
                &self.secrets.hash(REFRESH_TOKEN, &refresh_token),
                user.password_hash(),
                event.as_ref(),
            )
            .await?;
        if !started {
            return Err(UseCaseError::Unauthorized);
        }
        Ok(StartedSession {
            session,
            refresh_token,
        })
    }
}
