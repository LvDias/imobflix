use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{NewPassword, PasswordRepository};
use crate::enterprise::entities::{Notice, PasswordRecovery};

#[derive(Debug, PartialEq, Eq)]
pub struct ReplacedPassword {
    pub user_id: Uuid,
    pub password_hash: String,
    pub kept_session_id: Option<Uuid>,
}

#[derive(Default)]
pub struct StoredPasswords {
    pub recoveries: Vec<PasswordRecovery>,
    pub replaced: Vec<ReplacedPassword>,
    pub events: Vec<OutboxEvent>,
    pub notices: Vec<Notice>,
}

#[derive(Default)]
pub struct InMemoryPasswordRepository {
    stored: Mutex<StoredPasswords>,
}

impl InMemoryPasswordRepository {
    pub fn stored(&self) -> MutexGuard<'_, StoredPasswords> {
        self.stored.lock().unwrap()
    }
}

impl StoredPasswords {
    fn replace(&mut self, new: &NewPassword<'_>, kept_session_id: Option<Uuid>) {
        self.recoveries
            .retain(|recovery| recovery.user_id() != new.user_id);
        self.replaced.push(ReplacedPassword {
            user_id: new.user_id,
            password_hash: new.password_hash.to_string(),
            kept_session_id,
        });
        self.events.extend(new.event.cloned());
        self.notices.push(new.notice.clone());
    }
}

#[async_trait]
impl PasswordRepository for InMemoryPasswordRepository {
    async fn save_recovery(&self, recovery: &PasswordRecovery) -> Result<(), UseCaseError> {
        let mut stored = self.stored();
        stored
            .recoveries
            .retain(|other| other.user_id() != recovery.user_id());
        stored.recoveries.push(recovery.clone());
        Ok(())
    }

    async fn find_recovering_user(
        &self,
        token_hash: &str,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        Ok(self
            .stored()
            .recoveries
            .iter()
            .find(|recovery| recovery.token_hash() == token_hash && recovery.expires_at() > now)
            .map(PasswordRecovery::user_id))
    }

    async fn change(
        &self,
        new: &NewPassword<'_>,
        _checked_password_hash: &str,
        kept_session_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        self.stored().replace(new, Some(kept_session_id));
        Ok(true)
    }

    async fn reset(&self, new: &NewPassword<'_>, token_hash: &str) -> Result<bool, UseCaseError> {
        let user_id = self.find_recovering_user(token_hash, new.now).await?;
        if user_id != Some(new.user_id) {
            return Ok(false);
        }
        self.stored().replace(new, None);
        Ok(true)
    }
}
