use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use super::StoredProperty;
use crate::application::people::Entering;
use crate::application::scope::{SeenBy, Writer};
use crate::enterprise::entities::{OwnersChange, Property};

pub struct OwnersUpdate<'a> {
    pub writer: &'a Writer<'a>,
    pub before: Property,
    pub after: Property,
    pub change: OwnersChange,
    /// The added ones.
    pub entering: Entering,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

#[async_trait]
pub trait OwnerRepository: Send + Sync {
    async fn list_ids(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError>;

    /// Refuses who is no longer a customer, also when that happens at the same instant.
    async fn save(&self, update: OwnersUpdate<'_>) -> Result<(), UseCaseError>;

    /// The properties of an owner, the last changed first. Without the removed ones.
    async fn list_properties(
        &self,
        seen: SeenBy,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<StoredProperty>, u64), UseCaseError>;
}
