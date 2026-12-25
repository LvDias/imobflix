use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::enterprise::entities::{Property, Rental};
use crate::enterprise::value_objects::RentalEventKind;

/// What a rental does to its property. Its version always moves, so that a page read before it
/// saves nothing over it.
pub struct PropertyMove {
    pub before: Property,
    pub after: Property,
    /// Without one when only the version moves.
    pub audit: Option<OutboxEvent>,
}

pub struct RentalUpdate<'a> {
    pub actor: &'a Actor,
    pub rental: &'a Rental,
    /// The customers who enter the rental now.
    pub added_parties: &'a [Uuid],
    /// The ones who have to own the property now.
    pub added_landlords: &'a [Uuid],
    pub property: PropertyMove,
    pub event: RentalEventKind,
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
    /// The ones in force that have a date until then.
    async fn list_with_dates_until(
        &self,
        workspace_id: Uuid,
        until: Date,
    ) -> Result<Vec<(RentedProperty, Rental)>, UseCaseError>;
    /// The last to start first, whatever happened to the property.
    async fn list_of_contact(
        &self,
        workspace_id: Uuid,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<(RentedProperty, Rental)>, u64), UseCaseError>;
}
