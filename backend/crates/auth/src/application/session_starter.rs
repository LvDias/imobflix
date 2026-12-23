use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::ports::{HashPurpose, Secrets};
use crate::application::repositories::traits::SessionRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind, Session, User};
use crate::enterprise::value_objects::Device;

pub const REFRESH_TOKEN: HashPurpose<'static> = HashPurpose::Token("refresh");

pub struct StartedSession {
    pub session: Session,
    pub refresh_token: String,
}

pub struct SessionStarter {
    session_repository: Arc<dyn SessionRepository>,
    secrets: Arc<dyn Secrets>,
}

impl SessionStarter {
    pub fn new(session_repository: Arc<dyn SessionRepository>, secrets: Arc<dyn Secrets>) -> Self {
        Self {
            session_repository,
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
        let event = PersonEvent::new(
            PersonEventKind::SessionStarted,
            user.id(),
            Some(session.id()),
            now,
        );
        let started = self
            .session_repository
            .start(
                &session,
                &self.secrets.hash(REFRESH_TOKEN, &refresh_token),
                user.password_hash(),
                &event,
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
