use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{Notice, PersonEvent, RecoveryCode, SecondFactor, TwoFactor};

#[async_trait]
pub trait TwoFactorRepository: Send + Sync {
    async fn find_by_user_id(&self, user_id: Uuid) -> Result<Option<TwoFactor>, UseCaseError>;

    async fn start_setup(
        &self,
        two_factor: &TwoFactor,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    async fn enable(
        &self,
        id: Uuid,
        used_step: i64,
        recovery_codes: &[RecoveryCode],
        now: OffsetDateTime,
        event: &PersonEvent,
        notice: &Notice,
    ) -> Result<bool, UseCaseError>;

    /// The recovery codes that the sign-in attempt of this ticket already used.
    async fn find_used_by_ticket(
        &self,
        id: Uuid,
        ticket_hash: &str,
    ) -> Result<Vec<RecoveryCode>, UseCaseError>;

    async fn consume(
        &self,
        id: Uuid,
        factor: SecondFactor,
        ticket_hash: &str,
        now: OffsetDateTime,
        event: Option<&PersonEvent>,
    ) -> Result<Option<u64>, UseCaseError>;

    async fn disable(
        &self,
        id: Uuid,
        factor: SecondFactor,
        now: OffsetDateTime,
        event: &PersonEvent,
        notice: &Notice,
    ) -> Result<bool, UseCaseError>;
}
