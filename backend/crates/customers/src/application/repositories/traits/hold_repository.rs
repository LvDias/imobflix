use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// A deal that one departure keeps in the agency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldDeal {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub deal_id: Uuid,
}

#[async_trait]
pub trait HoldRepository: Send + Sync {
    /// The last day has passed.
    async fn expired(&self, today: Date) -> Result<Vec<HeldDeal>, UseCaseError>;

    /// Nothing happens when it was closed, or ended in another way, in the meantime.
    async fn expire(&self, held: HeldDeal, now: OffsetDateTime) -> Result<(), UseCaseError>;
}
