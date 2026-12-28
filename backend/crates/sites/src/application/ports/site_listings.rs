use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{OpenedFile, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{AreaUnit, Category, Guarantee, ListingSort, Purpose, SitePhoto, TaxPeriod};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleTerms {
    pub price_cents: i64,
    pub accepts_financing: bool,
    pub accepts_exchange: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RentTerms {
    /// Of a month, without condominium fee and property tax.
    pub rent_cents: i64,
    /// The ones accepted. A contract takes only one of them.
    pub guarantees: Vec<Guarantee>,
    /// A day that passed comes as it is.
    pub available_from: Option<Date>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyTax {
    pub amount_cents: i64,
    pub period: TaxPeriod,
}

/// `sale` and `rent` have only what is open now, and one of them is always there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingCard {
    /// It never goes to the public.
    pub property_id: Uuid,
    pub code_number: i32,
    /// The one of the site, or the automatic one made of public fields.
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
    pub area_unit: AreaUnit,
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

/// The amounts are of the purpose: the sale price, or the rent of a month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingFilter {
    pub purpose: Purpose,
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShownCounts {
    /// One for sale and for rent counts once.
    pub total: u64,
    /// Only the purposes that have something. One for sale and for rent counts in both.
    pub purposes: Vec<(Purpose, u64)>,
}

pub struct ListingPage {
    pub items: Vec<ListingCard>,
    pub total: u64,
    pub facets: ListingFacets,
}

pub struct Highlights {
    /// Without any chosen, they are the last ones published.
    pub are_chosen: bool,
    pub items: Vec<ListingCard>,
}

pub struct ListingAddress {
    pub code_number: i32,
    pub title: String,
    pub changed_at: OffsetDateTime,
}

/// A photo chosen for the site, looked for by its public key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyedPhoto {
    pub public_key: Uuid,
    /// Only for the panel, which says which property left.
    pub code_number: i32,
    /// `None` while the property is out of the site.
    pub shown: Option<ShownPhoto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPhoto {
    pub title: String,
    pub photo: SitePhoto,
}

/// What the public may see now. Each answer already passed the rule of the property and the one of each purpose, read
/// in that moment. Whether the site itself is on is of who calls.
#[async_trait]
pub trait SiteListings: Send + Sync {
    async fn counts(&self, workspace_id: Uuid) -> Result<ShownCounts, UseCaseError>;

    async fn page(
        &self,
        workspace_id: Uuid,
        filter: &ListingFilter,
        page: PageRequest,
    ) -> Result<ListingPage, UseCaseError>;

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

    async fn highlights(&self, workspace_id: Uuid) -> Result<Highlights, UseCaseError>;

    async fn addresses(&self, workspace_id: Uuid) -> Result<Vec<ListingAddress>, UseCaseError>;

    /// Without the ones of another account and of a property that was removed.
    async fn keyed_photos(
        &self,
        workspace_id: Uuid,
        public_keys: &[Uuid],
    ) -> Result<Vec<KeyedPhoto>, UseCaseError>;

    /// Of which account a photo is, before its file is read.
    async fn account_of_photo(&self, public_key: Uuid) -> Result<Option<Uuid>, UseCaseError>;

    /// `None` when the listing is out, or the photo does not have this width.
    async fn photo(&self, public_key: Uuid, width: u32)
    -> Result<Option<OpenedFile>, UseCaseError>;
}
