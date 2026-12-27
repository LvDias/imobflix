use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use super::PropertyTax;
use crate::application::scope::CatalogueViewer;
use crate::enterprise::entities::Photo;
use crate::enterprise::value_objects::{Category, PhotoVersion};

pub const OFFERS_PER_PAGE: usize = 12;
/// What the list shows of a filter. Only another filter reaches the rest.
pub const MAX_OFFERS_LISTED: usize = 120;
pub const MAX_PHOTO_WIDTH: u32 = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedCity {
    pub state: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfferedPlaces {
    pub cities: Vec<OfferedCity>,
    /// Of the city asked for. Empty without one.
    pub categories: Vec<Category>,
    pub districts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OfferedSort {
    #[default]
    Newest,
    PriceAsc,
    PriceDesc,
    /// Only with a category: hectares and square meters are never compared. Without it, the newest first.
    AreaDesc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedFilter {
    pub city: OfferedCity,
    pub category: Option<Category>,
    pub district: Option<String>,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
    pub min_bedrooms: Option<i16>,
    pub min_parking_spaces: Option<i16>,
    pub sort: OfferedSort,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedPhoto {
    /// Never the one of the site.
    pub catalogue_key: Uuid,
    pub caption: Option<String>,
    /// From the smallest to the largest, up to `MAX_PHOTO_WIDTH`.
    pub sizes: Vec<PhotoVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedCard {
    pub offer_id: Uuid,
    /// Never for another account.
    pub captor_workspace_id: Uuid,
    pub code_number: i32,
    pub title: String,
    pub category: Category,
    pub state: String,
    pub city: String,
    pub district: String,
    pub is_reserved: bool,
    pub price_cents: i64,
    pub private_area: Option<Decimal>,
    pub total_area: Option<Decimal>,
    pub bedrooms: Option<i16>,
    pub suites: Option<i16>,
    pub bathrooms: Option<i16>,
    pub parking_spaces: Option<i16>,
    pub cover: OfferedPhoto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedPage {
    pub items: Vec<OfferedCard>,
    /// Up to `MAX_OFFERS_LISTED`.
    pub total: u32,
    pub has_more: bool,
}

/// Why an offer is out, in the order of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferedHold {
    Restored,
    Sold,
    Rented,
    OffMarket,
    NoAuthorization,
    AuthorizationWithoutFile,
    PartnersNotConfirmed,
    NoPrice,
    NoPhoto,
    NotChecked,
    Held,
}

impl OfferedHold {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "restored" => Self::Restored,
            "sold" => Self::Sold,
            "rented" => Self::Rented,
            "off_market" => Self::OffMarket,
            "no_authorization" => Self::NoAuthorization,
            "authorization_without_file" => Self::AuthorizationWithoutFile,
            "partners_not_confirmed" => Self::PartnersNotConfirmed,
            "no_price" => Self::NoPrice,
            "no_photo" => Self::NoPhoto,
            "not_checked" => Self::NotChecked,
            "held" => Self::Held,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedProperty {
    pub card: OfferedCard,
    pub description: Option<String>,
    pub accepts_financing: bool,
    pub accepts_exchange: bool,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax: Option<PropertyTax>,
    pub rooms: Option<i16>,
    pub floors: Option<i16>,
    pub built_in: Option<i16>,
    pub furnished: Option<bool>,
    pub private_bathroom: Option<bool>,
    /// The cover is the first.
    pub photos: Vec<OfferedPhoto>,
    pub offered_on: Date,
    /// Only in an own one, which opens also while it is out.
    pub holds: Vec<OfferedHold>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedCaptor {
    pub workspace_id: Uuid,
    pub code_number: i32,
    pub is_reserved: bool,
}

/// Without `Debug`, so that no log has it.
#[derive(Clone, PartialEq, Eq)]
pub struct OfferedAddress {
    pub street: Option<String>,
    pub street_number: Option<String>,
    pub complement: Option<String>,
    pub block: Option<String>,
    pub unit: Option<String>,
    pub floor: Option<i16>,
    pub condominium_name: Option<String>,
    pub zip_code: Option<String>,
    pub district: String,
    pub city: String,
    pub state: String,
}

/// Every answer passed the gate at that moment, for this viewer. What is out, closed or of nobody is the same `None`.
#[async_trait]
pub trait OfferedPropertyRepository: Send + Sync {
    /// Only of what the list shows.
    async fn places(
        &self,
        viewer: &CatalogueViewer,
        city: Option<&OfferedCity>,
    ) -> Result<OfferedPlaces, UseCaseError>;

    /// Without the own ones. The first page is 1, and there is none after the 10th.
    async fn page(
        &self,
        viewer: &CatalogueViewer,
        filter: &OfferedFilter,
        page: u32,
    ) -> Result<OfferedPage, UseCaseError>;

    async fn offer(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
    ) -> Result<Option<OfferedProperty>, UseCaseError>;

    /// With its place in the storage, only for `OfferedProperties::photo`. `None` also for the key of another offer.
    async fn stored_photo(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
        catalogue_key: Uuid,
    ) -> Result<Option<Photo>, UseCaseError>;

    /// Also of an offer of the viewer: who asks for the address refuses the own one.
    async fn captor_of(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
    ) -> Result<Option<OfferedCaptor>, UseCaseError>;

    /// Each one with the id of its offer. One that `captor_of` would not find is not there.
    async fn captors_of(
        &self,
        viewer: &CatalogueViewer,
        offer_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, OfferedCaptor)>, UseCaseError>;

    /// The address, the gate, the number of the reader and the authorization of every day since `asked_on`, in one
    /// statement: a street that changes in between never leaves with the old number.
    async fn address(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
        asked_on: Date,
        reader_epoch: i64,
    ) -> Result<Option<OfferedAddress>, UseCaseError>;
}
