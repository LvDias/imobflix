use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Contact, Deal, HistoryChange, Lead};
use crate::enterprise::value_objects::Placement;

pub struct NewCard {
    pub contact: Option<Contact>,
    pub deal: Deal,
    pub lead: Lead,
}

pub struct DealOutcome<'a> {
    pub before: &'a Deal,
    pub after: &'a Deal,
    pub change: HistoryChange,
    pub checked_contacts: Vec<(Uuid, i64)>,
    pub events: &'a [OutboxEvent],
}

#[async_trait]
pub trait DealRepository: Send + Sync {
    async fn find_by_id(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Deal>, UseCaseError>;

    async fn insert(
        &self,
        card: &NewCard,
        author_id: Uuid,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        before: &Deal,
        after: &Deal,
        author_id: Uuid,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn place(
        &self,
        before: &Deal,
        after: &Deal,
        placement: Placement,
        author_id: Uuid,
        event: Option<&OutboxEvent>,
    ) -> Result<(), UseCaseError>;

    async fn conclude(&self, outcome: DealOutcome<'_>, author_id: Uuid)
    -> Result<(), UseCaseError>;

    async fn remove(&self, deal: &Deal, event: &OutboxEvent) -> Result<(), UseCaseError>;
}
