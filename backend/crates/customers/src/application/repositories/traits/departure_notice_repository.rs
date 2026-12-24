use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

/// Someone who left and was not told yet about every customer who waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untold {
    pub user_id: Uuid,
    /// Of the last departure. It is the id of the e-mail too, so a repeated one is not delivered twice.
    pub departure_id: Uuid,
    /// All of them, also the ones without documents and the ones told before.
    pub customers: i64,
}

#[async_trait]
pub trait DepartureNoticeRepository: Send + Sync {
    async fn untold(&self) -> Result<Vec<Untold>, UseCaseError>;

    /// False when it is not time to try again, or another server is sending it.
    async fn claim(&self, user_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError>;

    async fn told(&self, user_id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError>;
}
