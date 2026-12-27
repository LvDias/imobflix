use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;

/// Another module keeps what each person has to do.
#[async_trait]
pub trait AppointmentHours: Send + Sync {
    /// Each hour after `from` and up to `until` with something open, in charge of `actor` and that they may see now.
    async fn between(
        &self,
        actor: &Actor,
        from: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Vec<OffsetDateTime>, UseCaseError>;
}
