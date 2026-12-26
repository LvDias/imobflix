use async_trait::async_trait;
use shared_kernel::{AuditChanges, OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::people::Entering;
use crate::application::scope::{SeenBy, Writer};
use crate::enterprise::entities::{Adjustment, MonthControl, Property, Rental};
use crate::enterprise::value_objects::{RentalEventKind, RentalField};

/// What a rental does to its property. Its version always moves, so that a page read before it
/// saves nothing over it.
pub struct PropertyMove {
    pub before: Property,
    pub after: Property,
    /// Without one when only the version moves.
    pub audit: Option<OutboxEvent>,
}

pub struct RentalEvent {
    pub kind: RentalEventKind,
    pub fields: Vec<RentalField>,
}

pub enum AdjustmentChange {
    Added(Adjustment),
    Undone(Uuid),
}

/// A line of the history. Its dates and its penalty are the ones of that moment.
pub struct RentalChange {
    pub event: RentalEvent,
    pub adjustment: Option<Adjustment>,
    pub ends_on: Option<Date>,
    pub ended_on: Option<Date>,
    pub penalty_cents: Option<i64>,
    /// None in what happened before the property arrived.
    pub member_id: Option<Uuid>,
    pub occurred_at: OffsetDateTime,
}

pub struct RentalUpdate<'a> {
    pub writer: &'a Writer<'a>,
    pub rental: &'a Rental,
    /// The ones who have to be customers now: who enters it, or everybody when an ending is undone.
    pub entering: &'a Entering,
    /// The ones who have to own the property now: who enters it, or every landlord when an ending is undone.
    pub added_landlords: &'a [Uuid],
    pub property: PropertyMove,
    /// Of the months, only when who pays a charge was chosen with it.
    pub control: Option<MonthControl>,
    /// Without one the history says nothing.
    pub event: Option<RentalEvent>,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

/// What a line of a list shows of the property of a rental.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RentedProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub is_removed: bool,
}

#[async_trait]
pub trait RentalRepository: Send + Sync {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Rental>, UseCaseError>;
    /// The one in force first, and then the last to start.
    async fn list(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<Rental>, u64), UseCaseError>;
    async fn find_in_force(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<Rental>, UseCaseError>;
    /// Whether the property has an owner, and no rental in force.
    async fn is_free(&self, workspace_id: Uuid, property_id: Uuid) -> Result<bool, UseCaseError>;
    /// The one that the same person already registered in the same property with the same key.
    /// `NotFound` when the key is of anything else.
    async fn find_repeated(&self, one: &Rental) -> Result<Option<Rental>, UseCaseError>;
    /// The one that stays, which is an earlier one when the key was repeated. `Refused` when the
    /// property already has one in force, also when that happens at the same instant.
    async fn register(&self, update: RentalUpdate<'_>) -> Result<Rental, UseCaseError>;
    /// `Conflict` when it is not in that version any more.
    async fn save(
        &self,
        update: RentalUpdate<'_>,
        before_version: i64,
        adjustment: Option<AdjustmentChange>,
    ) -> Result<(), UseCaseError>;
    /// It, its history and its files. The answer is the keys of the files, for the storage. `Conflict`
    /// when it is not in that version any more. The audit gains the ids of the files.
    async fn remove(
        &self,
        writer: &Writer<'_>,
        rental: &Rental,
        property: PropertyMove,
        member_id: Uuid,
        changes: AuditChanges,
    ) -> Result<Vec<String>, UseCaseError>;
    /// The newest first.
    async fn list_changes(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<RentalChange>, u64), UseCaseError>;
    /// The ones in force that have a date until `Rental::noticed_until`.
    async fn list_with_dates_until(
        &self,
        seen: SeenBy,
        until: [Date; 3],
    ) -> Result<Vec<(RentedProperty, Rental)>, UseCaseError>;
    /// The last to start first, whatever happened to the property.
    async fn list_of_contact(
        &self,
        seen: SeenBy,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<(RentedProperty, Rental)>, u64), UseCaseError>;
}
