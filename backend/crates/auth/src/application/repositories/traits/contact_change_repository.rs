use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{ContactChange, Notice, PersonEvent, VerificationCode};
use crate::enterprise::value_objects::ContactChannel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactChangeOutcome {
    Changed,
    InUse,
    Refused,
}

#[async_trait]
pub trait ContactChangeRepository: Send + Sync {
    async fn save(
        &self,
        change: &ContactChange,
        code: &VerificationCode,
        checked_password_hash: &str,
    ) -> Result<bool, UseCaseError>;

    async fn find(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
    ) -> Result<Option<ContactChange>, UseCaseError>;

    async fn apply(
        &self,
        change: &ContactChange,
        code: &VerificationCode,
        event: &PersonEvent,
        notice: &Notice,
        now: OffsetDateTime,
    ) -> Result<ContactChangeOutcome, UseCaseError>;
}
