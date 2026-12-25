use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use uuid::Uuid;

use super::{ErasureRequestAudit, HoldTakes};
use crate::application::attempt::Attempt;
use crate::application::ports::{AccountPeople, RegisteredDevelopment, RegisteredProperty};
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

/// A development linked now, at the versions its fields were copied from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DevelopmentCopied {
    pub id: Uuid,
    pub version: i64,
    pub catalog_version: i64,
    /// Its id and version.
    pub floor_plan: Option<(Uuid, i64)>,
}

impl From<&RegisteredDevelopment> for DevelopmentCopied {
    fn from(development: &RegisteredDevelopment) -> Self {
        let plan = development.floor_plan.as_ref();
        Self {
            id: development.id,
            version: development.version,
            catalog_version: development.catalog_version,
            floor_plan: plan.map(|plan| (plan.id, plan.version)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkCopied {
    Property(PropertyCopied),
    Development(DevelopmentCopied),
}

pub struct NewCard {
    pub contact: Option<Contact>,
    pub origin: Option<Origin>,
    pub deal: Deal,
    pub lead: Lead,
    pub linked: Option<LinkCopied>,
}

/// `content` is all that was sent, to tell a repetition from another deal.
#[derive(Clone, PartialEq, Eq)]
pub struct DealAttempt {
    pub attempt: Attempt,
    pub content: String,
}

impl DealAttempt {
    pub fn another_content() -> UseCaseError {
        UseCaseError::Refused(
            "Este envio já criou um negócio com outros dados. Confira os negócios antes de repetir.".into(),
        )
    }
}

pub struct DealEdit<'a> {
    pub receivers: &'a [Uuid],
    pub before: &'a Deal,
    pub after: &'a Deal,
    pub linked: Option<LinkCopied>,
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
    /// Asked for only when the end of a hold takes one of them out of the agency.
    pub confirmed: HoldTakes,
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

    /// What the attempt already registered. 404 when it was removed, is out of the scope or came from somebody
    /// else, and refused when it had another content.
    async fn registered_by(
        &self,
        scope: Scope,
        attempt: &DealAttempt,
    ) -> Result<Option<Deal>, UseCaseError>;

    /// An attempt that already registered one answers as `registered_by`, and writes nothing, not even the contact.
    async fn insert(
        &self,
        scope: Scope,
        card: &NewCard,
        author_id: Uuid,
        attempt: Option<&DealAttempt>,
        events: &[OutboxEvent],
    ) -> Result<Option<Deal>, UseCaseError>;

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
