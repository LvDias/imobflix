use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::scope::Writer;
use crate::enterprise::entities::Photo;
use crate::enterprise::value_objects::{
    Category, Guarantee, PhotoVersion, PriceKind, PropertyHold, PurposeHold, TaxPeriod,
};

pub const MAX_LISTINGS: i64 = 200;
pub const MAX_HIGHLIGHTS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleTerms {
    pub price_cents: i64,
    pub accepts_financing: bool,
    pub accepts_exchange: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RentTerms {
    pub rent_cents: i64,
    pub guarantees: Vec<Guarantee>,
    pub available_from: Option<Date>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyTax {
    pub amount_cents: i64,
    pub period: TaxPeriod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitePhoto {
    pub public_key: Uuid,
    pub caption: Option<String>,
    /// From the smallest to the largest.
    pub sizes: Vec<PhotoVersion>,
}

/// `sale` and `rent` have only what is open now, and one of them is always there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingCard {
    /// Never for the public.
    pub property_id: Uuid,
    pub code_number: i32,
    pub title: String,
    pub category: Category,
    pub state: String,
    pub city: String,
    pub district: String,
    pub is_reserved: bool,
    pub sale: Option<SaleTerms>,
    pub rent: Option<RentTerms>,
    pub private_area: Option<Decimal>,
    pub total_area: Option<Decimal>,
    pub bedrooms: Option<i16>,
    pub suites: Option<i16>,
    pub bathrooms: Option<i16>,
    pub parking_spaces: Option<i16>,
    pub cover: SitePhoto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteListing {
    pub card: ListingCard,
    pub description: Option<String>,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax: Option<PropertyTax>,
    pub rooms: Option<i16>,
    pub floors: Option<i16>,
    pub built_in: Option<i16>,
    pub furnished: Option<bool>,
    pub private_bathroom: Option<bool>,
    /// The cover is the first.
    pub photos: Vec<SitePhoto>,
    pub published_at: OffsetDateTime,
    pub changed_at: OffsetDateTime,
}

/// The price is the one of the purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListingSort {
    #[default]
    Newest,
    PriceAsc,
    PriceDesc,
    /// Only with a category: hectares and square meters are never compared. Without it, the newest first.
    AreaDesc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingFilter {
    pub purpose: PriceKind,
    pub category: Option<Category>,
    pub city: Option<String>,
    pub district: Option<String>,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
    pub min_bedrooms: Option<i16>,
    pub min_parking_spaces: Option<i16>,
    pub sort: ListingSort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceCount {
    pub name: String,
    pub count: u64,
}

/// Counted in the whole purpose, not in what the other filters left.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListingFacets {
    pub categories: Vec<(Category, u64)>,
    pub cities: Vec<PlaceCount>,
    pub districts: Vec<PlaceCount>,
}

pub struct FoundListings {
    pub items: Vec<ListingCard>,
    pub total: u64,
    pub facets: ListingFacets,
}

/// One for sale and for rent counts once in `total`, and in both purposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShownCounts {
    pub total: u64,
    pub for_sale: u64,
    pub for_rent: u64,
}

/// A photo chosen for the site, looked for by its public key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyedPhoto {
    pub public_key: Uuid,
    pub code_number: i32,
    /// `None` while the property is out of what the public sees.
    pub shown: Option<ShownPhoto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPhoto {
    pub title: String,
    pub photo: SitePhoto,
}

pub struct ListingAddress {
    pub code_number: i32,
    pub title: String,
    pub changed_at: OffsetDateTime,
}

/// One purpose that the property has, open or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurposeState {
    pub purpose: PriceKind,
    pub price_cents: Option<i64>,
    /// The first one is the one to show.
    pub holds: Vec<PurposeHold>,
    pub authorization_ends_on: Option<Date>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingRow {
    pub property_id: Uuid,
    pub code_number: i32,
    pub title: String,
    pub cover: Option<Photo>,
    pub is_chosen: bool,
    pub is_reserved: bool,
    pub holds: Vec<PropertyHold>,
    pub purposes: Vec<PurposeState>,
    pub highlight_position: Option<i16>,
    /// The internal text changed after the one of the site was checked.
    pub has_changed_text: bool,
    pub new_photos: u32,
    /// Zero for a property that was never chosen.
    pub version: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListingCounts {
    pub chosen: u32,
    pub shown: u32,
    pub shown_for_sale: u32,
    pub shown_for_rent: u32,
    pub with_hold: u32,
    /// Among `with_hold`, the ones with a text that changed after the check.
    pub waiting_check: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListingRowFilter {
    /// `false`: the ones that may still be chosen.
    pub is_chosen: bool,
    /// Only the ones that nothing but the check of the texts keeps out.
    pub only_ready: bool,
    /// Only the chosen ones that are out, in one purpose or in all of them.
    pub has_hold: bool,
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftPhoto {
    pub photo: Photo,
    pub is_chosen: bool,
    /// The one of the site, or of the property while it was never chosen.
    pub caption: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingDraft {
    pub row: ListingRow,
    /// `None`: the automatic one is shown.
    pub title: Option<String>,
    pub automatic_title: String,
    /// The one of the site, or of the property while it was never chosen.
    pub description: Option<String>,
    pub property_description: Option<String>,
    /// In the order of the property.
    pub photos: Vec<DraftPhoto>,
    /// Of what was read of the property. The change sends it back.
    pub source_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenPhoto {
    pub photo_id: Uuid,
    pub caption: Option<String>,
}

pub struct SiteListingChange {
    pub property_id: Uuid,
    /// The one that the person read. Zero when it was never chosen.
    pub version: i64,
    pub source_hash: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub photos: Vec<ChosenPhoto>,
    /// The ones that the person could see, chosen or not. The others are new.
    pub seen_photo_ids: Vec<Uuid>,
    /// Nobody read the texts and the photos in this write: the last check, and what is new since then, stay.
    pub keeps_new_photos: bool,
    pub member_id: Uuid,
}

/// The first ones are for the public, and only have what passes the rule at that moment.
#[async_trait]
pub trait SiteListingRepository: Send + Sync {
    async fn shown_counts(&self, workspace_id: Uuid) -> Result<ShownCounts, UseCaseError>;

    async fn page(
        &self,
        workspace_id: Uuid,
        filter: &ListingFilter,
        page: PageRequest,
    ) -> Result<FoundListings, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        code_number: i32,
    ) -> Result<Option<SiteListing>, UseCaseError>;

    /// Others of the same district, with a purpose in common.
    async fn similar(
        &self,
        workspace_id: Uuid,
        code_number: i32,
        limit: u32,
    ) -> Result<Vec<ListingCard>, UseCaseError>;

    /// Whether they were chosen. Without any, they are the last ones published.
    async fn highlights(
        &self,
        workspace_id: Uuid,
    ) -> Result<(bool, Vec<ListingCard>), UseCaseError>;

    async fn addresses(&self, workspace_id: Uuid) -> Result<Vec<ListingAddress>, UseCaseError>;

    /// The ones among `public_keys` that are of this account. A removed property has none.
    async fn keyed_photos(
        &self,
        workspace_id: Uuid,
        public_keys: &[Uuid],
    ) -> Result<Vec<KeyedPhoto>, UseCaseError>;

    async fn account_of_photo(&self, public_key: Uuid) -> Result<Option<Uuid>, UseCaseError>;

    async fn shown_photo(&self, public_key: Uuid) -> Result<Option<Photo>, UseCaseError>;

    async fn counts(&self, workspace_id: Uuid) -> Result<ListingCounts, UseCaseError>;

    async fn rows(
        &self,
        workspace_id: Uuid,
        filter: &ListingRowFilter,
        code_number: Option<i32>,
        page: PageRequest,
    ) -> Result<(Vec<ListingRow>, u64), UseCaseError>;

    async fn row(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<ListingRow>, UseCaseError>;

    async fn draft(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<ListingDraft>, UseCaseError>;

    async fn save(
        &self,
        writer: &Writer<'_>,
        change: SiteListingChange,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn take_off(
        &self,
        writer: &Writer<'_>,
        property_id: Uuid,
        version: i64,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn highlight(
        &self,
        writer: &Writer<'_>,
        property_ids: &[Uuid],
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn record(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
