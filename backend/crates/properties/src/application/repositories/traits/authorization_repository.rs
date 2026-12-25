use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::people::Entering;
use crate::application::scope::{SeenBy, Writer};
use crate::enterprise::entities::Authorization;
use crate::enterprise::value_objects::{AuthorizationEventKind, AuthorizationField, PriceKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationEvent {
    pub kind: AuthorizationEventKind,
    pub fields: Vec<AuthorizationField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationChange {
    pub event: AuthorizationEvent,
    /// None in what happened before the property arrived.
    pub member_id: Option<Uuid>,
    pub occurred_at: OffsetDateTime,
}

/// Of the one that counts for these purposes of an offered property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationNotice {
    pub property_id: Uuid,
    pub code: String,
    pub title: String,
    pub kinds: Vec<PriceKind>,
    pub ends_on: Date,
}

pub struct AuthorizationUpdate<'a> {
    pub writer: &'a Writer<'a>,
    pub authorization: &'a Authorization,
    /// The signers that have to own the property now.
    pub entering: &'a Entering,
    /// Whether its purpose has to be one of the property.
    pub is_new_purpose: bool,
    pub event: AuthorizationEvent,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

#[async_trait]
pub trait AuthorizationRepository: Send + Sync {
    /// Every one, the last to start first. `NotFound` when the property is not here or was removed.
    async fn list(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Vec<Authorization>, UseCaseError>;
    /// The one that the same person already registered with the same key.
    async fn find_repeated(
        &self,
        one: &Authorization,
    ) -> Result<Option<Authorization>, UseCaseError>;
    /// Refuses what `register` would refuse, before the file is stored.
    async fn check(&self, update: &AuthorizationUpdate<'_>) -> Result<(), UseCaseError>;
    /// The one that stays, which is an earlier one when the key was repeated.
    async fn register(
        &self,
        update: AuthorizationUpdate<'_>,
    ) -> Result<Authorization, UseCaseError>;
    /// `Conflict` unless the stored one is of the version before.
    async fn save(&self, update: AuthorizationUpdate<'_>) -> Result<(), UseCaseError>;
    /// Newest first.
    async fn list_changes(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<AuthorizationChange>, u64), UseCaseError>;
    /// The ones that ended, or end until then, unless by hand. The first to end comes first.
    async fn list_notices(
        &self,
        seen: SeenBy,
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<AuthorizationNotice>, u64), UseCaseError>;
    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
