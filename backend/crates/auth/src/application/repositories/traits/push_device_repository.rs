use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::Member;

pub struct PushDevice {
    pub session_id: Uuid,
    /// Encrypted.
    pub subscription: Vec<u8>,
    /// In the account that is active in the session.
    pub member: Member,
}

#[async_trait]
pub trait PushDeviceRepository: Send + Sync {
    async fn exists(&self, session_id: Uuid) -> Result<bool, UseCaseError>;

    /// Takes the place of the one of the session, and of the same browser in another one. Fails when nothing was saved.
    async fn save(
        &self,
        user: &SignedInUser,
        subscription: &[u8],
        endpoint_hash: &str,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn delete(&self, session_id: Uuid) -> Result<(), UseCaseError>;

    async fn delete_of_ended_sessions(&self, now: OffsetDateTime) -> Result<(), UseCaseError>;

    /// The ones whose session goes on, in an account that is neither suspended nor closed.
    async fn list_live(&self, now: OffsetDateTime) -> Result<Vec<PushDevice>, UseCaseError>;

    /// False when it was already told, also by another copy of the API, or when since the list the session ended, went to
    /// another account, the person left this one, or the account or the login was closed or suspended.
    async fn claim(
        &self,
        device: &PushDevice,
        hour: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    async fn release(&self, session_id: Uuid, hour: OffsetDateTime) -> Result<(), UseCaseError>;
}
