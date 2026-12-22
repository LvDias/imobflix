use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{Notice, PasswordRecovery};

pub struct NewPassword<'a> {
    pub user_id: Uuid,
    pub password_hash: &'a str,
    pub event: Option<&'a OutboxEvent>,
    pub notice: &'a Notice,
    pub now: OffsetDateTime,
}

#[async_trait]
pub trait PasswordRepository: Send + Sync {
    async fn save_recovery(&self, recovery: &PasswordRecovery) -> Result<(), UseCaseError>;

    async fn find_recovering_user(
        &self,
        token_hash: &str,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError>;

    async fn change(
        &self,
        new: &NewPassword<'_>,
        checked_password_hash: &str,
        kept_session_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    async fn reset(&self, new: &NewPassword<'_>, token_hash: &str) -> Result<bool, UseCaseError>;
}
