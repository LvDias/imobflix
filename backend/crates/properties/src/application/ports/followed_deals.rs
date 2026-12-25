use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::FollowedStage;

/// A deal of somebody else, as the captor of its property follows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedDeal {
    pub property_id: Uuid,
    pub stage: FollowedStage,
    pub since: Option<OffsetDateTime>,
    /// The first name and the last initial.
    pub customer_name: Option<String>,
}

#[async_trait]
pub trait FollowedDeals: Send + Sync {
    /// The last that moved first, without the ones that the actor sees. The caller has checked that the actor
    /// is the captor of each property.
    async fn list(
        &self,
        actor: &Actor,
        property_ids: &[Uuid],
        page: PageRequest,
    ) -> Result<(Vec<FollowedDeal>, u64), UseCaseError>;
}
