use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::SiteListingChange;
use crate::application::scope::Writer;
use crate::enterprise::entities::Photo;

pub const MAX_OFFERS: usize = 200;
pub const MAX_READERS: usize = 30;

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
    /// Also of one that is not for sale any more.
    NoPrice,
    NoPhoto,
    NotChecked,
    /// By our team.
    Held,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferAudience {
    Everyone,
    /// The accounts, from 1 to `MAX_READERS`.
    Chosen(Vec<Uuid>),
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
    pub cover: Option<Photo>,
    pub price_cents: Option<i64>,
    pub is_reserved: bool,
    pub is_on_site: bool,
    /// `None`: it is not in the catalogue.
    pub offer: Option<DeskOffer>,
    /// Also of one that was never offered: what it lacks. The first one is the one to show.
    pub holds: Vec<OfferHold>,
    /// The last day of the authorization in force for sale.
    pub authorization_ends_on: Option<Date>,
    /// The one of the copy, which every write of the offer raises too. Zero for a property that never had a copy.
    pub version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeskFilter {
    /// `false`: the ones that may still be offered.
    pub is_offered: bool,
    /// Only the ones that nothing but the check of the texts and of the authorization holds.
    pub only_ready: bool,
    pub search: Option<String>,
}

/// One of the own account, offered or not, by its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnProperty {
    pub property_id: Uuid,
    pub code_number: i32,
    pub title: String,
}

pub struct OfferChange {
    pub copy: SiteListingChange,
    pub is_on_site: bool,
    /// `None`: out of the catalogue.
    pub audience: Option<OfferAudience>,
    /// The authorization in force, with its signed file, covers other brokers.
    pub confirms_partners: bool,
}

/// One offer of a confirmation after a restore.
pub struct OfferToConfirm<'a> {
    pub writer: Writer<'a>,
    pub property_id: Uuid,
    pub version: i64,
    pub audit: OutboxEvent,
}

/// Of the own account, and nothing of another one.
#[async_trait]
pub trait CatalogueDeskRepository: Send + Sync {
    async fn rows(
        &self,
        workspace_id: Uuid,
        filter: &DeskFilter,
        code_number: Option<i32>,
        page: PageRequest,
    ) -> Result<(Vec<DeskRow>, u64), UseCaseError>;

    /// In the order asked. One that is not in the account is left out.
    async fn find(
        &self,
        workspace_id: Uuid,
        property_ids: &[Uuid],
    ) -> Result<Vec<DeskRow>, UseCaseError>;

    /// Somebody asked for the address of the offer of this property.
    async fn has_askers(&self, workspace_id: Uuid, property_id: Uuid)
    -> Result<bool, UseCaseError>;

    /// Without the removed and the anonymized.
    async fn of_codes(
        &self,
        workspace_id: Uuid,
        code_numbers: &[i32],
    ) -> Result<Vec<OwnProperty>, UseCaseError>;

    /// The offers that wait for the captor after a restore.
    async fn count_waiting(&self, workspace_id: Uuid) -> Result<u32, UseCaseError>;

    async fn save(
        &self,
        writer: &Writer<'_>,
        change: OfferChange,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// It closes the offer. The copy stays, and so does the site.
    async fn take_out(
        &self,
        writer: &Writer<'_>,
        property_id: Uuid,
        version: i64,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// All of them or none, by id of the property. To everyone, each of them has to be so already; to chosen ones, they
    /// are written before the offer appears.
    async fn confirm(
        &self,
        offers: &[OfferToConfirm<'_>],
        audience: &OfferAudience,
    ) -> Result<(), UseCaseError>;
}
