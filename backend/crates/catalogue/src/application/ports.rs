use std::collections::BTreeMap;

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::switches::{Creci, ListedAccount};

/// An account that takes part now, and the captors who do too. Only `CatalogueDoor` makes one, at each request: a
/// function that takes it reads something of another account, and one that takes a `workspace_id` never does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueReader {
    workspace_id: Uuid,
    captors: Vec<Uuid>,
}

impl CatalogueReader {
    pub(crate) fn new(workspace_id: Uuid, captors: Vec<Uuid>) -> Self {
        Self {
            workspace_id,
            captors,
        }
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    /// Whose offers may be read. The own account is one of them.
    pub fn captors(&self) -> &[Uuid] {
        &self.captors
    }
}

/// Of criterion 8, and nothing else of the profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broker {
    /// It never goes to another account.
    pub workspace_id: Uuid,
    pub professional_name: String,
    pub creci: Creci,
    pub is_company: bool,
    /// As typed in the profile, which has no state for them.
    pub cities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct City {
    pub state: String,
    pub name: String,
}

/// Why an account of the list does not take part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingItem {
    ProfessionalName,
    Document,
    Creci,
    /// The one of the profile is not the one that our team looked at.
    ListedCreci,
    /// Our team suspended or refused it.
    CreciCheck,
    Photo,
    Address,
    ServiceArea,
}

/// Over `auth`. It never reads a block: `CatalogueDoor` takes the blocked ones out before asking.
#[async_trait]
pub trait BrokerDirectory: Send + Sync {
    /// The ones among these that take part (criterion 1), by one question for all of them:
    /// - the account is individual, not suspended and not closed: `suspended_at` and `deleted_at` are null;
    /// - its owner is in it and has a login: neither the row of `auth.members` nor the one of `auth.users` is deleted;
    /// - nothing is missing in the profile of that owner, and its CRECI is the one of the list.
    ///
    /// The first two are the join of `PostgresPublicBrokerRepository::profile`, in `auth`.
    async fn taking_part(&self, listed: &[ListedAccount]) -> Result<Vec<Broker>, UseCaseError>;

    /// The member of this person in the own account, for the columns of who did it. `None` for who left it.
    async fn member_of(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError>;

    /// By id, everybody who was ever a member of the own account, also who left. Empty when it only ever had one: there
    /// is nobody to tell apart.
    async fn member_names(
        &self,
        workspace_id: Uuid,
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError>;

    /// The number of criterion 29 of each account that exists.
    async fn access_epochs(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, i64>, UseCaseError>;

    /// Empty when nothing is missing.
    async fn missing(&self, listed: &ListedAccount) -> Result<Vec<MissingItem>, UseCaseError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Apartment,
    Studio,
    Flat,
    Loft,
    Penthouse,
    House,
    Townhouse,
    CondominiumHouse,
    Office,
    Store,
    FloorSlab,
    CommercialPoint,
    Lot,
    Land,
    Smallholding,
    CountryPlace,
    Farm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaUnit {
    SquareMeter,
    Hectare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxPeriod {
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyTax {
    pub amount_cents: i64,
    pub period: TaxPeriod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CataloguePhoto {
    /// Random and of the catalogue alone. Never the one of the site.
    pub catalogue_key: Uuid,
    pub caption: Option<String>,
    /// From the smallest to the largest, up to 1,024 px, never empty.
    pub sizes: Vec<ImageSize>,
}

/// The columns of criterion 7, in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferCard {
    pub offer_id: Uuid,
    /// It never goes to another account: it finds the name and the CRECI.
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
    pub area_unit: AreaUnit,
    pub bedrooms: Option<i16>,
    pub suites: Option<i16>,
    pub bathrooms: Option<i16>,
    pub parking_spaces: Option<i16>,
    pub cover: CataloguePhoto,
}

/// The columns of criterion 7, in the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub card: OfferCard,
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
    pub photos: Vec<CataloguePhoto>,
    pub offered_on: Date,
    /// Only in an offer of the reader, which opens also while it is out. Without a price or a ready photo there is no
    /// page to show, and it does not open: the desk says why.
    pub holds: Vec<OfferHold>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OfferSort {
    #[default]
    Newest,
    PriceAsc,
    PriceDesc,
    AreaDesc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferFilter {
    pub city: City,
    pub category: Option<Category>,
    pub district: Option<String>,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
    pub min_bedrooms: Option<i16>,
    pub min_parking_spaces: Option<i16>,
    pub sort: OfferSort,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfferPage {
    pub items: Vec<OfferCard>,
    /// Up to 120.
    pub total: u32,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfferPlaces {
    pub cities: Vec<City>,
    /// Of the city asked for. Empty without one.
    pub categories: Vec<Category>,
    pub districts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferCaptor {
    pub workspace_id: Uuid,
    pub code_number: i32,
    pub is_reserved: bool,
}

/// Over `properties`. Every answer passed the gate of criterion 11 in that moment, for this reader.
#[async_trait]
pub trait OfferReader: Send + Sync {
    async fn places(
        &self,
        reader: &CatalogueReader,
        city: Option<&City>,
    ) -> Result<OfferPlaces, UseCaseError>;

    /// 12 for each page, without the own ones.
    async fn page(
        &self,
        reader: &CatalogueReader,
        filter: &OfferFilter,
        page: u32,
    ) -> Result<OfferPage, UseCaseError>;

    async fn offer(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
    ) -> Result<Option<Offer>, UseCaseError>;

    /// WebP. `None` also for the key of another offer and for a width that the photo does not have.
    async fn photo(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
        catalogue_key: Uuid,
        width: u32,
    ) -> Result<Option<Vec<u8>>, UseCaseError>;

    /// Also of an offer of the reader: who asks for the address refuses the own one.
    async fn captor_of(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
    ) -> Result<Option<OfferCaptor>, UseCaseError>;

    /// The same for the offers of a page, in one reading. One that the reader does not see is not in the answer.
    async fn captors_of(
        &self,
        reader: &CatalogueReader,
        offer_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, OfferCaptor>, UseCaseError>;
}

/// The columns of criterion 25, read from the property at each opening and never stored.
#[derive(Clone, PartialEq, Eq)]
pub struct FullAddress {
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

/// Over `properties`, after the gate.
#[async_trait]
pub trait ReleasedAddress: Send + Sync {
    /// `None` also when `reader_epoch`, the number of the request, is not the one of now, and when the authorization
    /// confirmed was not the one in force on every day since `asked_on`. All of it in the one statement that reads the
    /// address: read apart, a street changed in between would leave with the old number.
    ///
    /// Who opens (criterion 29): this reading; then, in one transaction, the request locked, its state and its three
    /// numbers checked again, the day and the audit stored; the commit; and only then the answer.
    async fn read(
        &self,
        reader: &CatalogueReader,
        offer_id: Uuid,
        asked_on: Date,
        reader_epoch: i64,
    ) -> Result<Option<FullAddress>, UseCaseError>;
}

/// Why an offer is out, in the order of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferHold {
    /// It came back from a backup, and the captor did not confirm it yet.
    Restored,
    Sold,
    Rented,
    OffMarket,
    NoAuthorization,
    AuthorizationWithoutFile,
    /// Another authorization, or another signed file, took the place of the one confirmed.
    PartnersNotConfirmed,
    NoPrice,
    NoPhoto,
    NotChecked,
    /// By our team.
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferAudience {
    Everyone,
    /// The accounts, from 1 to 30.
    Chosen(Vec<Uuid>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskImage {
    pub size: ImageSize,
    /// Signed for a few minutes: only for the account that owns the property.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskOffer {
    pub offer_id: Uuid,
    pub audience: OfferAudience,
    /// The hour of the backup that it came back from, while it waits for the captor.
    pub restored_from: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskRow {
    pub property_id: Uuid,
    pub code_number: i32,
    pub title: String,
    pub cover: Vec<DeskImage>,
    pub price_cents: Option<i64>,
    pub is_reserved: bool,
    pub is_on_site: bool,
    /// `None`: it is not in the catalogue.
    pub offer: Option<DeskOffer>,
    /// Also of one that was never offered: what it lacks. The first one is the one to show.
    pub holds: Vec<OfferHold>,
    /// The last day of the authorization in force for sale.
    pub authorization_ends_on: Option<Date>,
    /// The one of the copy, `site_listings.version`, which every write of the offer raises too: two counters added
    /// may repeat. Zero for a property that never had a copy.
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskPhoto {
    pub photo_id: Uuid,
    pub images: Vec<DeskImage>,
    pub is_chosen: bool,
    pub caption: Option<String>,
}

/// The one copy that serves the site and the catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskDraft {
    pub row: DeskRow,
    pub title: Option<String>,
    pub automatic_title: String,
    pub description: Option<String>,
    pub property_description: Option<String>,
    pub photos: Vec<DeskPhoto>,
    /// Somebody asked for the address of this offer.
    pub has_askers: bool,
    /// The text of the property changed after the one of the copy was checked.
    pub has_changed_text: bool,
    /// Not seen at the last check, and out of the copy.
    pub new_photos: u32,
    /// Of what was read of the property. The save sends it back, and with another one now it is a conflict.
    pub source_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenPhoto {
    pub photo_id: Uuid,
    pub caption: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOffer {
    pub property_id: Uuid,
    pub version: i64,
    pub source_hash: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub photos: Vec<ChosenPhoto>,
    pub is_checked: bool,
    pub accepts_findings: bool,
    /// The photos that the person could see, chosen or not. Any other one is told as new.
    pub seen_photo_ids: Vec<Uuid>,
    pub keeps_new_photos: bool,
    pub is_on_site: bool,
    /// `None`: out of the catalogue.
    pub audience: Option<OfferAudience>,
    /// The mark of criterion 12, about the authorization in force and its signed file.
    pub confirms_partners: bool,
}

/// Of a request received, also after its offer was taken out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnProperty {
    pub property_id: Uuid,
    pub code_number: i32,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeskFilter {
    /// `false`: the ones that may still be offered.
    pub is_offered: bool,
    pub only_ready: bool,
    pub search: Option<String>,
}

/// Over `properties`, for the captor and only about their own account. Each one checks what the person may do and
/// writes the audit.
#[async_trait]
pub trait OfferDesk: Send + Sync {
    async fn list(
        &self,
        actor: &Actor,
        filter: &DeskFilter,
        page: PageRequest,
    ) -> Result<(Vec<DeskRow>, u64), UseCaseError>;

    async fn draft(&self, actor: &Actor, property_id: Uuid) -> Result<DeskDraft, UseCaseError>;

    /// In the own account, offered or not. Without the removed and the anonymized.
    async fn properties_of_codes(
        &self,
        actor: &Actor,
        code_numbers: &[i32],
    ) -> Result<Vec<OwnProperty>, UseCaseError>;

    /// How many offers of the own account came back from a backup and wait for the captor.
    async fn to_confirm(&self, actor: &Actor) -> Result<u32, UseCaseError>;

    async fn save(&self, actor: &Actor, offer: SaveOffer) -> Result<DeskRow, UseCaseError>;

    /// It closes the offer. The copy stays, and so does the site.
    async fn take_out(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<DeskRow, UseCaseError>;

    /// All of them or none. One to chosen accounts among them is a validation error.
    async fn confirm_everyone(
        &self,
        actor: &Actor,
        offers: &[(Uuid, i64)],
    ) -> Result<Vec<DeskRow>, UseCaseError>;

    /// The audience is written before the offer appears, in the same transaction.
    async fn confirm_chosen(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
        readers: &[Uuid],
    ) -> Result<DeskRow, UseCaseError>;
}

/// Why the number of a reader in an offer went up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpochCause {
    AuthorizationOrOwner,
    Address,
    Audience,
    OfferClosed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessNumber {
    pub epoch: i64,
    /// Of the last time that it went up.
    pub cause: Option<EpochCause>,
    /// The authorization confirmed was the one that counted on every day since the one asked about, in force or not. One
    /// that takes the place by its first day raises no number.
    pub had_authorization: bool,
}

/// Over `properties`: the number of one reader in one offer (criterion 29).
#[async_trait]
pub trait OfferAccess: Send + Sync {
    /// Makes the line, or reads the one that is there. Before the request is written.
    async fn open(&self, reader: &CatalogueReader, offer_id: Uuid) -> Result<i64, UseCaseError>;

    /// `None` when the offer was closed or this account never asked. The captor releases only with the number of the
    /// request and with `had_authorization` since `asked_on`.
    async fn current(
        &self,
        offer_id: Uuid,
        reader_workspace_id: Uuid,
        asked_on: Date,
    ) -> Result<Option<AccessNumber>, UseCaseError>;
}

/// The number of `auth`, which counts it.
pub const CRECIS_PER_DAY: usize = 20;

/// Over the limiter of `auth`. Past the number, `UseCaseError` says until when.
#[async_trait]
pub trait CatalogueLimits: Send + Sync {
    /// 30 a minute for each person: the pages of the list and the options of its filters, together.
    async fn page_of_list(&self, user_id: Uuid) -> Result<(), UseCaseError>;

    /// `CRECIS_PER_DAY` for each account, all of them or none. One that it searched today does not count again.
    async fn creci_search(&self, workspace_id: Uuid, crecis: &[Creci]) -> Result<(), UseCaseError>;
}
