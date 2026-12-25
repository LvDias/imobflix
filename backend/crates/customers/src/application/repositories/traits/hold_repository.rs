use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// A deal that one departure keeps in the agency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldDeal {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub deal_id: Uuid,
}

/// What ends in the agency with a hold: what does leave, or what the reader confirmed. Each one is
/// confirmed by itself, because a colleague may end another hold after the page was read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HoldTakes {
    pub deal: bool,
    pub customer: bool,
    /// One of the broker who left, that waited for a customer.
    pub property: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldRelease {
    pub deal_id: Uuid,
    pub version: i64,
    pub confirmed: HoldTakes,
}

#[async_trait]
pub trait HoldRepository: Send + Sync {
    /// The last day has passed.
    async fn expired(&self, today: Date) -> Result<Vec<HeldDeal>, UseCaseError>;

    /// Nothing happens when it was closed, or ended in another way, in the meantime.
    async fn expire(&self, held: HeldDeal, now: OffsetDateTime) -> Result<(), UseCaseError>;

    async fn release(
        &self,
        actor: &Actor,
        release: HoldRelease,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;
}
