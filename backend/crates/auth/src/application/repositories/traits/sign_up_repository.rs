use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{MarketingConsent, ResendBlock, SignUp, VerificationCode};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Phone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    Confirmed { is_completed: bool },
    InUse,
    Refused,
}

#[async_trait]
pub trait SignUpRepository: Send + Sync {
    async fn create(
        &self,
        sign_up: &SignUp,
        password_hash: &str,
        codes: &[&VerificationCode],
    ) -> Result<(), UseCaseError>;

    async fn find_code(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
    ) -> Result<Option<VerificationCode>, UseCaseError>;

    async fn replace_code(
        &self,
        code: &VerificationCode,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn replace_phone(
        &self,
        phone: &Phone,
        code: &VerificationCode,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    async fn mark_sent(
        &self,
        code_id: Uuid,
        expires_at: OffsetDateTime,
        resend_at: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn delay_resend(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
        resend_at: OffsetDateTime,
        block: Option<ResendBlock>,
    ) -> Result<(), UseCaseError>;

    async fn count_attempt(
        &self,
        code_id: Uuid,
        max_attempts: i32,
    ) -> Result<Option<i32>, UseCaseError>;

    async fn confirm(
        &self,
        code: &VerificationCode,
        address: &ContactAddress,
        now: OffsetDateTime,
    ) -> Result<Confirmation, UseCaseError>;

    async fn find_marketing_consent(
        &self,
        user_id: Uuid,
    ) -> Result<Option<MarketingConsent>, UseCaseError>;

    async fn save_marketing_consent(
        &self,
        user_id: Uuid,
        granted: bool,
        now: OffsetDateTime,
        audit: Option<OutboxEvent>,
    ) -> Result<(), UseCaseError>;
}
