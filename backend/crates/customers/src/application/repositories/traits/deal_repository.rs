use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use uuid::Uuid;

use super::ErasureRequestAudit;
use crate::application::ports::{AccountPeople, RegisteredProperty};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, Deal, HistoryChange, Lead};
use crate::enterprise::value_objects::{Origin, Placement};

/// A property linked now, at the version its fields were copied from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropertyCopied {
    pub id: Uuid,
    pub version: i64,
}

impl From<&RegisteredProperty> for PropertyCopied {
    fn from(property: &RegisteredProperty) -> Self {
        Self {
            id: property.id,
            version: property.version,
        }
    }
}

pub struct NewCard {
    pub contact: Option<Contact>,
    pub origin: Option<Origin>,
    pub deal: Deal,
    pub lead: Lead,
    pub property: Option<PropertyCopied>,
}

pub struct DealEdit<'a> {
    pub receivers: &'a [Uuid],
    pub before: &'a Deal,
    pub after: &'a Deal,
    pub property: Option<PropertyCopied>,
    pub event: &'a OutboxEvent,
}

pub struct DealOutcome<'a> {
    pub actor: &'a Actor,
    pub before: &'a Deal,
    pub after: &'a Deal,
    pub change: HistoryChange,
    pub checked_contacts: Vec<(Uuid, i64)>,
    pub events: &'a [OutboxEvent],
    pub requests: Option<RequestsToErase<'a>>,
    /// Whoever asked read that the customer leaves the agency. Asked for only when one does.
    pub confirms_departure: bool,
}

/// Closing holds the open requests to erase the people of the deal, or asks about them.
/// Reopening ends it.
pub struct RequestsToErase<'a> {
    pub people: AccountPeople,
    /// The requests whoever closes read about. Only these are confirmed by the closing itself.
    pub shown: Vec<Uuid>,
    pub audit: ErasureRequestAudit<'a>,
}

#[async_trait]
pub trait DealRepository: Send + Sync {
    async fn find_by_id(&self, scope: Scope, id: Uuid) -> Result<Option<Deal>, UseCaseError>;

    async fn insert(
        &self,
        scope: Scope,
        card: &NewCard,
        author_id: Uuid,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        edit: DealEdit<'_>,
        author_id: Uuid,
    ) -> Result<(), UseCaseError>;

    async fn place(
        &self,
        scope: Scope,
        before: &Deal,
        after: &Deal,
        placement: Placement,
        author_id: Uuid,
        event: Option<&OutboxEvent>,
    ) -> Result<(), UseCaseError>;

    async fn conclude(
        &self,
        scope: Scope,
        outcome: DealOutcome<'_>,
        author_id: Uuid,
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        scope: Scope,
        deal: &Deal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
