use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::ReferralReason;
use crate::application::scope::SeenBy;
use crate::enterprise::entities::{PriceChange, Property};
use crate::enterprise::value_objects::{
    ArrivedAuthorization, BelongsTo, Category, HistoryKind, PriceKind, Section, Status,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredProperty {
    pub property: Property,
    pub has_price_history: bool,
    /// Whether the texts that the site of the broker shows were checked. `None`: it is not one of the site.
    pub is_checked_for_site: Option<bool>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

pub struct PropertyChange {
    pub kind: HistoryKind,
    pub before: Property,
    pub after: Property,
    pub member_id: Uuid,
    pub audit: OutboxEvent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertySort {
    Updated,
    PriceAsc,
    PriceDesc,
    AreaAsc,
    AreaDesc,
}

/// By what counts for one of the purposes of the property, or for the purpose of the filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationFilter {
    /// The ones near their end too.
    InForce,
    /// Near its end or after it, unless it was ended by hand.
    Expiring,
    /// None that started, or one that was ended by hand.
    Missing,
}

#[derive(Debug, Clone)]
pub struct PropertyFilter {
    pub text: Option<String>,
    /// Who has `text` in the name: it is also found by one of these, where the reader sees everything of it.
    pub owner_ids: Vec<Uuid>,
    pub code_number: Option<i32>,
    pub purpose: Option<PriceKind>,
    pub statuses: Vec<Status>,
    pub category: Option<Category>,
    pub state: Option<String>,
    pub city: Option<String>,
    pub district: Option<String>,
    pub price_from: Option<i64>,
    pub price_to: Option<i64>,
    pub bedrooms_from: Option<i16>,
    pub without_anonymized: bool,
    pub authorization: Option<AuthorizationFilter>,
    pub belongs_to: Option<BelongsTo>,
    /// Each of these has to be the captor, so two different ones find nothing.
    pub captor_member_ids: Vec<Uuid>,
    pub may_be_repeated: bool,
    pub without_captor: bool,
    /// The ones that arrived from an agency and nobody marked as seen.
    pub new_arrivals: bool,
    pub sort: PropertySort,
}

impl PropertyFilter {
    /// Nothing chosen but the statuses.
    pub fn of(statuses: &[Status]) -> Self {
        Self {
            text: None,
            owner_ids: Vec::new(),
            code_number: None,
            purpose: None,
            statuses: statuses.to_vec(),
            category: None,
            state: None,
            city: None,
            district: None,
            price_from: None,
            price_to: None,
            bedrooms_from: None,
            without_anonymized: false,
            authorization: None,
            belongs_to: None,
            captor_member_ids: Vec::new(),
            may_be_repeated: false,
            without_captor: false,
            new_arrivals: false,
            sort: PropertySort::Updated,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyGroup {
    Status,
    Purpose,
    Category,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub city: String,
    pub district: String,
    pub removed_at: OffsetDateTime,
    pub removed_by_member_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatePlaces {
    pub state: String,
    pub city: String,
    pub districts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyAddress {
    pub zip_code: String,
    pub number: String,
    pub street: Option<String>,
    pub complement: Option<String>,
    pub block: Option<String>,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressMatch {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub district: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricedLine {
    pub price: PriceChange,
    /// None in what happened before the property arrived.
    pub changed_by_member_id: Option<Uuid>,
    pub changed_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryEvent {
    Registered,
    Updated(Vec<Section>),
    PriceChanged(PriceChange),
    /// Without them when somebody else changed it before the property arrived.
    StatusChanged {
        from: Option<Status>,
        to: Option<Status>,
    },
    Removed,
    Restored,
    /// In the individual account of a broker who left an agency.
    Arrived,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryLine {
    pub event: HistoryEvent,
    /// None when it came from the erasure of the owner, and in what happened before the property arrived.
    pub changed_by_member_id: Option<Uuid>,
    pub changed_at: OffsetDateTime,
    /// Only of a referral that changed or was removed.
    pub reason: Option<ReferralReason>,
}

/// What to check in a property that came with its broker from an agency, which is never named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivalToReview {
    pub arrived_at: OffsetDateTime,
    pub reviewed_at: Option<OffsetDateTime>,
    pub authorization: Option<ArrivedAuthorization>,
    /// The kind of each one: never its name.
    pub missing_files: Vec<String>,
    pub has_rental_without_party: bool,
}

#[async_trait]
pub trait PropertyRepository: Send + Sync {
    /// The same action again answers the first one, and in an agency only to who sent it.
    async fn register(
        &self,
        actor: &Actor,
        property: &Property,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<StoredProperty>, UseCaseError>;

    async fn find_removed(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Property>, UseCaseError>;

    async fn save(&self, actor: &Actor, change: PropertyChange) -> Result<(), UseCaseError>;

    async fn has_rental_in_force(&self, workspace_id: Uuid, id: Uuid)
    -> Result<bool, UseCaseError>;

    /// To transfer to a landlord or to return to a tenant.
    async fn has_pending_money(&self, workspace_id: Uuid, id: Uuid) -> Result<bool, UseCaseError>;

    /// Refuses a captor who, with the membership held, cannot capture.
    async fn change_captor(
        &self,
        actor: &Actor,
        captor_member_id: Uuid,
        change: PropertyChange,
    ) -> Result<(), UseCaseError>;

    async fn list(
        &self,
        seen: SeenBy,
        filter: &PropertyFilter,
        page: PageRequest,
    ) -> Result<(Vec<StoredProperty>, u64), UseCaseError>;

    /// How many of the ones that `list` finds have each code. A code that nobody has does not come.
    async fn count_by(
        &self,
        seen: SeenBy,
        filter: &PropertyFilter,
        group: PropertyGroup,
    ) -> Result<HashMap<String, u64>, UseCaseError>;

    async fn list_removed(
        &self,
        seen: SeenBy,
        page: PageRequest,
    ) -> Result<(Vec<RemovedProperty>, u64), UseCaseError>;

    /// Of each of `ids`, the others with the same whole address or the same registry number, a few of each.
    async fn list_repeated(
        &self,
        seen: SeenBy,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, AddressMatch)>, UseCaseError>;

    /// Without the removed ones, in no order.
    async fn list_captured(&self, seen: SeenBy) -> Result<Vec<CapturedProperty>, UseCaseError>;

    /// Each one once, in no order.
    async fn list_captors(&self, seen: SeenBy) -> Result<Vec<Uuid>, UseCaseError>;

    /// Of these, the ones that arrived and nobody marked as seen.
    async fn new_arrivals(
        &self,
        workspace_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError>;

    async fn find_arrival(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ArrivalToReview>, UseCaseError>;

    /// The first time stays, and is the only one recorded. Not found: it did not arrive.
    async fn review_arrival(
        &self,
        actor: &Actor,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn list_places(&self, seen: SeenBy) -> Result<Vec<StatePlaces>, UseCaseError>;

    async fn list_matches(
        &self,
        seen: SeenBy,
        address: &PropertyAddress,
        except_id: Option<Uuid>,
    ) -> Result<Vec<AddressMatch>, UseCaseError>;

    async fn list_price_changes(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PricedLine>, u64), UseCaseError>;

    async fn list_history(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<HistoryLine>, u64), UseCaseError>;
}
