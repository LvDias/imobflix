use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::{ContactConsent, KeptByRental, LabelTag};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Contact, ContactDocument, DataBlock, Deal, ErasureStatus, ErasureTarget, Lead, PreviousContact,
    PropertySearch, Proposal, ReferralState, RequestStatus,
};
use crate::enterprise::value_objects::{FunnelKind, Ownership, retention};

pub type DealAudit<'a> =
    &'a (dyn Fn(&Deal, &Deal) -> Result<OutboxEvent, UseCaseError> + Send + Sync);
pub type ErasureAudit<'a> =
    &'a (dyn Fn(&Erased) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

pub struct ContactMerge<'a> {
    pub scope: Scope,
    pub before: &'a Contact,
    pub after: &'a Contact,
    pub removed: &'a Contact,
    pub author_id: Uuid,
    pub audit: &'a (dyn Fn(Option<Uuid>) -> Result<[OutboxEvent; 2], UseCaseError> + Send + Sync),
    pub deal_audit: DealAudit<'a>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum MergeResult {
    Merged,
    OppositeSides {
        deal_id: Uuid,
        property_title: Option<String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErasedProperties {
    pub ids: Vec<Uuid>,
    pub authorization_ids: Vec<Uuid>,
    pub rental_file_ids: Vec<Uuid>,
    /// For the caller to delete after the commit.
    pub storage_keys: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Erased {
    /// The ones that nobody else owned.
    pub property_ids: Vec<Uuid>,
    /// The ones that nobody else gave.
    pub authorization_ids: Vec<Uuid>,
    /// Of every rental they were in.
    pub rental_file_ids: Vec<Uuid>,
    pub deal_ids: Vec<Uuid>,
    pub contact_document_ids: Vec<Uuid>,
    pub storage_keys: Vec<String>,
    /// The other open requests about the customer, which ended with it.
    pub erasure_request_ids: Vec<Uuid>,
    /// The ones that the deals left. Never in the audit, which would lead from a deal to its unit.
    pub unit_ids: Vec<Uuid>,
    pub reservation_ids: Vec<Uuid>,
}

/// What the preview said that would be erased, as who asks saw it.
#[derive(Debug, Clone, Default)]
pub struct ShownToErase {
    pub property_ids: Vec<Uuid>,
    pub authorization_ids: Vec<Uuid>,
    pub rental_file_ids: Vec<Uuid>,
    pub unit_ids: Vec<Uuid>,
    pub reservation_ids: Vec<Uuid>,
}

impl ShownToErase {
    /// Who asked did not see that one more goes, and it does not come back.
    pub fn require(&self, goes: &ShownToErase) -> Result<(), UseCaseError> {
        let was_shown = |goes: &[Uuid], shown: &[Uuid]| goes.iter().all(|id| shown.contains(id));
        if was_shown(&goes.property_ids, &self.property_ids)
            && was_shown(&goes.authorization_ids, &self.authorization_ids)
            && was_shown(&goes.rental_file_ids, &self.rental_file_ids)
            && was_shown(&goes.unit_ids, &self.unit_ids)
            && was_shown(&goes.reservation_ids, &self.reservation_ids)
        {
            return Ok(());
        }
        Err(UseCaseError::Conflict(
            "properties, authorizations, files of a rental or units changed since the preview"
                .into(),
        ))
    }
}

impl Erased {
    pub fn require_shown(&self, shown: &ShownToErase) -> Result<(), UseCaseError> {
        shown.require(&ShownToErase {
            property_ids: self.property_ids.clone(),
            authorization_ids: self.authorization_ids.clone(),
            rental_file_ids: self.rental_file_ids.clone(),
            unit_ids: self.unit_ids.clone(),
            reservation_ids: self.reservation_ids.clone(),
        })
    }
}

/// What erasing a customer would do to the properties today, with what stays.
pub struct ItemsToErase {
    pub properties: Vec<OwnedProperty>,
    pub in_properties: PropertiesPreview,
}

impl ItemsToErase {
    /// Only what leaves.
    pub fn ids(&self) -> ShownToErase {
        let alone = self.properties.iter().filter(|one| !one.has_other_owners);
        let authorizations = self.in_properties.erased_authorizations.iter();
        let files = self.in_properties.rental_files.iter();
        let units = self.in_properties.leaving_units.iter();
        let reservations = units.clone().flat_map(|unit| &unit.reservations);
        ShownToErase {
            property_ids: alone.map(|one| one.id).collect(),
            authorization_ids: authorizations.flat_map(|one| one.ids.clone()).collect(),
            rental_file_ids: files.map(|file| file.id).collect(),
            unit_ids: units.map(|unit| unit.id).collect(),
            reservation_ids: reservations.map(|one| one.id).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnonymizeResult {
    Anonymized(Box<Erased>),
    OtherName,
    Retained {
        closed_on: Date,
        /// They owned the property of that deal.
        as_owner: bool,
        /// What closed is a rental they were in.
        of_rental: bool,
    },
}

pub struct Exported<T> {
    pub item: T,
    pub is_removed: bool,
}

pub struct OwnedProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub is_removed: bool,
    /// With its broker, and its page does not open.
    pub has_left: bool,
    pub has_other_owners: bool,
}

/// Of a property, and still stored after the person is anonymized, because it is of others too.
pub struct KeptPropertyFile {
    pub property_id: Uuid,
    pub code: String,
    pub is_removed: bool,
    pub has_left: bool,
    /// As `properties` names it.
    pub kind: String,
    /// Of the document, or of the authorization.
    pub id: Uuid,
    pub file_name: String,
}

/// The photos that stay in a property.
pub struct KeptPropertyPhotos {
    pub property_id: Uuid,
    pub code: String,
    pub is_removed: bool,
    pub has_left: bool,
    pub count: i64,
}

/// The authorizations of a property that the person gave.
pub struct PropertyAuthorizations {
    pub property_id: Uuid,
    pub code: String,
    pub is_removed: bool,
    pub has_left: bool,
    pub ids: Vec<Uuid>,
    pub signed_files: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RentalLink {
    Party,
    /// Left the contract after receiving a transfer.
    PaidLandlord,
    /// Only the last owner of the property.
    LastOwner,
}

/// A rental that keeps the data of the person, without the other parties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonRental {
    pub link: RentalLink,
    pub property_id: Uuid,
    pub code: String,
    pub is_property_removed: bool,
    pub has_left: bool,
    pub ends_on: Option<Date>,
    /// None while it is in force, whatever its dates say.
    pub ended_on: Option<Date>,
}

const WHILE_IT_LASTS: &str = "Os dados dela só podem ser apagados depois que a locação acabar.";

impl PersonRental {
    /// From what day it lets the person be erased. None while it is in force.
    pub fn allowed_on(&self) -> Option<Date> {
        self.ended_on.map(retention::may_erase_from)
    }

    pub fn keeps_data(&self, today: Date) -> bool {
        self.allowed_on().is_none_or(|from| today < from)
    }

    pub fn has_end_passed(&self, today: Date) -> bool {
        self.ended_on.is_none() && self.ends_on.is_some_and(|end| end < today)
    }

    /// Why one in force does not let the person leave. It asks for nothing: with the properties off, nobody can end it.
    pub fn refusal(&self, today: Date) -> Option<String> {
        if self.ended_on.is_some() {
            return None;
        }
        let code = &self.code;
        Some(match self.ends_on.filter(|_| self.has_end_passed(today)) {
            Some(end) => {
                let (day, month, year) = (end.day(), u8::from(end.month()), end.year());
                format!(
                    "O prazo da locação do imóvel {code} terminou em {day:02}/{month:02}/{year}, \
                     e não há registro de que ela acabou. {WHILE_IT_LASTS}"
                )
            }
            None => match self.link {
                RentalLink::Party => format!(
                    "Esta pessoa está na locação em vigor do imóvel {code}. \
                     {WHILE_IT_LASTS}"
                ),
                RentalLink::PaidLandlord => format!(
                    "Esta pessoa recebeu repasses da locação em vigor do imóvel {code}. \
                     {WHILE_IT_LASTS}"
                ),
                RentalLink::LastOwner => format!(
                    "O imóvel {code} está alugado e esta pessoa é a única proprietária. \
                     {WHILE_IT_LASTS}"
                ),
            },
        })
    }
}

/// The contract or an inspection, without the name of the file, which may have the one of another
/// party.
pub struct PersonRentalFile {
    pub id: Uuid,
    pub property_id: Uuid,
    pub code: String,
    pub is_property_removed: bool,
    pub has_left: bool,
    /// As `properties` names it.
    pub kind: String,
    pub sent_at: OffsetDateTime,
    /// Of the rental.
    pub ended_on: Option<Date>,
}

/// A rental with money of somebody, where nothing more can be recorded once the person is erased.
pub struct PendingRental {
    /// Otherwise the property is emptied with the person, its only owner, and the money is of others.
    pub is_party: bool,
    pub property_id: Uuid,
    pub code: String,
    pub is_property_removed: bool,
    pub has_left: bool,
    pub has_money_to_transfer: bool,
    pub has_excess_to_return: bool,
}

/// What anonymizing a person does in the properties they own, authorized or rent.
#[derive(Default)]
pub struct PropertiesPreview {
    /// To be reviewed by hand, as the photos.
    pub kept_files: Vec<KeptPropertyFile>,
    pub kept_photos: Vec<KeptPropertyPhotos>,
    /// Given with somebody else.
    pub kept_authorizations: Vec<PropertyAuthorizations>,
    /// Given only by the person, also for a property they do not own.
    pub erased_authorizations: Vec<PropertyAuthorizations>,
    /// Of every rental they are in, also of the ones that still keep their data.
    pub rental_files: Vec<PersonRentalFile>,
    pub pending_rentals: Vec<PendingRental>,
    /// Of a property of theirs alone, some did not arrive yet from the account that the broker left.
    pub erases_waiting_files: bool,
    /// A rental of theirs in a property that did not arrive yet.
    pub kept_on_the_way: Option<KeptByRental>,
    /// Of the deals that are erased with the person. The units stay, without the deals.
    pub leaving_units: Vec<DealUnit>,
}

/// A unit that a deal is linked to or reserved, removed or not, with only the reservations of the deals asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealUnit {
    pub id: Uuid,
    pub block: Option<String>,
    pub number: String,
    pub development_name: String,
    pub reservations: Vec<DealReservation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DealReservation {
    pub id: Uuid,
    pub deal_id: Uuid,
    pub created_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
    /// None while it is open, also after its end.
    pub closed_at: Option<OffsetDateTime>,
    /// As `properties` names it.
    pub closed_as: Option<String>,
}

/// The ids that lost their deals.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftUnits {
    pub unit_ids: Vec<Uuid>,
    pub reservation_ids: Vec<Uuid>,
}

/// Without the content.
pub struct ExportedPropertyPhoto {
    pub caption: Option<String>,
    pub sent_at: OffsetDateTime,
}

/// Without the content and the name, which may be of another owner.
pub struct ExportedPropertyDocument {
    /// As `properties` names it.
    pub kind: String,
    pub sent_at: OffsetDateTime,
}

/// The options come as `properties` stores them.
pub struct ExportedAuthorization {
    pub property_code: String,
    pub purpose: String,
    pub given_to: String,
    pub is_exclusive: bool,
    pub exclusive_until: Option<Date>,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub ended_on: Option<Date>,
    pub fee_cents: Option<i64>,
    pub fee_percentage: Option<String>,
    pub file_sent_at: Option<OffsetDateTime>,
}

pub struct ExportedRentAdjustment {
    pub starts_on: Date,
    pub old_rent_cents: i64,
    pub new_rent_cents: i64,
    pub percentage: Option<String>,
}

/// What the other parties do not know of each other.
pub struct ExportedLandlordTerms {
    pub rent_receiver: Option<String>,
    pub fee_cents: Option<i64>,
    pub fee_percentage: Option<String>,
    pub fee_base: Option<String>,
    pub transfer_day: Option<i16>,
    pub brokerage_cents: Option<i64>,
    /// Only theirs.
    pub transfer_percentage: Option<String>,
}

/// Without the content and the name, which may be of another party.
pub struct ExportedRentalFile {
    /// As `properties` names it.
    pub kind: String,
    pub sent_at: OffsetDateTime,
}

/// The options come as `properties` stores them.
pub struct ExportedRental {
    pub property_code: String,
    pub roles: Vec<String>,
    pub kind: String,
    pub starts_on: Date,
    pub ends_on: Option<Date>,
    pub ended_on: Option<Date>,
    /// Before any adjustment.
    pub rent_cents: i64,
    pub adjustments: Vec<ExportedRentAdjustment>,
    /// Without the text, which may speak of another party.
    pub has_adjustment_index: bool,
    pub next_adjustment_on: Option<Date>,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub due_day: i16,
    pub guarantee: Option<String>,
    pub guarantee_ends_on: Option<Date>,
    pub agreed_penalty_cents: Option<i64>,
    pub penalty_cents: Option<i64>,
    /// Without the text, which may speak of another party.
    pub has_ending_reason: bool,
    /// Only when the person is a landlord.
    pub landlord: Option<ExportedLandlordTerms>,
    pub months: Vec<ExportedRentalMonth>,
    pub files: Vec<ExportedRentalFile>,
}

pub struct ExportedTenantReceipt {
    pub received_on: Date,
    pub amount_cents: i64,
    pub late_charges_cents: i64,
}

/// What a landlord does not read.
pub struct ExportedTenantMonth {
    pub receipts: Vec<ExportedTenantReceipt>,
    pub returned_cents: i64,
}

/// What a tenant does not read. Of the whole rental, which may have another landlord.
pub struct ExportedLandlordMonth {
    pub received_cents: i64,
    pub late_charges_cents: i64,
    pub earned_fee_cents: i64,
    pub deducted_cents: i64,
}

pub struct ExportedRentalMonth {
    pub month: String,
    pub due_on: Date,
    pub rent_cents: i64,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub is_dismissed: bool,
    pub tenant: Option<ExportedTenantMonth>,
    pub landlord: Option<ExportedLandlordMonth>,
}

/// Made to the person, who may be out of the contract.
pub struct ExportedRentalTransfer {
    pub property_code: String,
    pub month: String,
    pub transferred_on: Date,
    pub amount_cents: i64,
}

/// The options come as `properties` stores them.
pub struct ExportedProperty {
    pub code: String,
    pub linked_at: OffsetDateTime,
    pub title: String,
    pub status: String,
    pub purpose: String,
    pub category: String,
    pub state: String,
    pub city: String,
    pub district: String,
    pub zip_code: Option<String>,
    pub street: Option<String>,
    pub number: Option<String>,
    pub complement: Option<String>,
    pub block: Option<String>,
    pub unit: Option<String>,
    pub condominium_name: Option<String>,
    pub reference_points: Vec<String>,
    pub registry_number: Option<String>,
    pub sale_price_cents: Option<i64>,
    pub rent_cents: Option<i64>,
    pub condominium_fee_cents: Option<i64>,
    pub property_tax_cents: Option<i64>,
    pub property_tax_period: Option<String>,
    pub description: Option<String>,
    pub private_notes: Option<String>,
    pub photos: Vec<ExportedPropertyPhoto>,
    pub documents: Vec<ExportedPropertyDocument>,
}

pub struct SharedDeal {
    pub id: Uuid,
    pub property_title: Option<String>,
    pub is_removed: bool,
    /// With its broker, and its page does not open.
    pub has_left: bool,
}

/// Another record with the same document. Nobody erases it together.
pub struct SamePerson {
    pub id: Uuid,
    pub name: String,
    pub is_removed: bool,
}

pub struct ExportedDeal {
    pub deal: Deal,
    /// Of the development the deal is linked to.
    pub developer: Option<String>,
    /// The linked one and the ones it reserved, with only its own reservations.
    pub units: Vec<DealUnit>,
    pub stage: String,
    pub funnel: FunnelKind,
    pub is_only_person: bool,
    pub checklist: Vec<Exported<(String, bool)>>,
}

pub struct ExportedActivity {
    pub kind: String,
    pub deal_id: Option<Uuid>,
    pub occurred_at: OffsetDateTime,
    pub text: Option<String>,
    pub amount_cents: Option<i64>,
    pub proposal: Option<Proposal>,
}

pub struct ExportedFollowUp {
    pub action: String,
    pub deal_id: Option<Uuid>,
    pub due_on: Date,
    pub due_time: Option<Time>,
    pub completed_at: Option<OffsetDateTime>,
    pub is_visit: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptValue {
    pub block: DataBlock,
    pub value: Value,
    pub replaced_at: Option<OffsetDateTime>,
}

pub struct ExportedOwnershipRequest {
    pub to: Ownership,
    pub status: RequestStatus,
    pub reason: Option<String>,
    pub created_at: OffsetDateTime,
}

/// Without who asked or contested.
pub struct ExportedErasureRequest {
    pub target: ErasureTarget,
    pub status: ErasureStatus,
    pub reason: Option<String>,
    pub contest_reason: Option<String>,
    pub created_at: OffsetDateTime,
}

pub struct ExportedPreviousContact {
    pub previous: PreviousContact,
    pub replaced_at: OffsetDateTime,
}

/// Who referred is known to the account, and not named here.
pub struct ExportedReferral {
    pub recorded_at: OffsetDateTime,
    pub note: Option<String>,
    pub invalid_reason: Option<String>,
}

/// Without the name of who was referred.
pub struct ExportedMadeReferral {
    pub recorded_at: OffsetDateTime,
    pub state: ReferralState,
}

/// Of a property of the person, by its code. None in `recorded_at` when only the reasons of one that was removed are
/// left.
pub struct ExportedPropertyReferral {
    pub property_code: String,
    pub recorded_at: Option<OffsetDateTime>,
    pub note: Option<String>,
    pub invalid_reason: Option<String>,
    /// Why it changed or was removed.
    pub changes: Vec<String>,
}

pub struct PropertyReferral {
    pub export: ExportedPropertyReferral,
    /// Who the texts are about: the one of now, and the ones of each change.
    pub referrer_id: Option<Uuid>,
    pub changed_referrers: Vec<Vec<Uuid>>,
}

#[derive(Default)]
pub struct PropertyReferrals {
    /// Of what the person owns.
    pub received: Vec<PropertyReferral>,
    /// By the person, without the property.
    pub made: Vec<ExportedMadeReferral>,
}

pub struct ContactExport {
    pub previous_contacts: Vec<ExportedPreviousContact>,
    pub ownership_requests: Vec<ExportedOwnershipRequest>,
    pub erasure_requests: Vec<ExportedErasureRequest>,
    pub kept_values: Vec<KeptValue>,
    pub contact: Contact,
    pub merged_contacts: Vec<Contact>,
    pub labels: Vec<Exported<LabelTag>>,
    pub leads: Vec<Exported<Lead>>,
    pub consents: Vec<ContactConsent>,
    pub deals: Vec<Exported<ExportedDeal>>,
    pub activities: Vec<Exported<ExportedActivity>>,
    pub follow_ups: Vec<Exported<ExportedFollowUp>>,
    pub documents: Vec<Exported<ContactDocument>>,
    /// Still stored, but no screen opens them.
    pub files_of_removed_deals: usize,
    pub properties: Vec<Exported<ExportedProperty>>,
    /// The days a deal closed about a property that was theirs.
    pub closings_as_owner: Vec<Date>,
    /// Also of properties that the person does not own any more.
    pub property_authorizations: Vec<Exported<ExportedAuthorization>>,
    pub rentals: Vec<Exported<ExportedRental>>,
    pub rental_transfers: Vec<Exported<ExportedRentalTransfer>>,
    pub referral: Option<ExportedReferral>,
    pub referrals_made: Vec<ExportedMadeReferral>,
    pub property_referrals: Vec<ExportedPropertyReferral>,
    pub property_referrals_made: Vec<ExportedMadeReferral>,
    pub property_search: Option<PropertySearch>,
}

pub struct RemovedContact {
    pub id: Uuid,
    pub name: String,
    pub whatsapp_last_digits: Option<String>,
    pub removed_at: OffsetDateTime,
    /// Another broker brought it: erasing gives them time to contest.
    pub takes_a_request: bool,
    /// About the whole customer. One about a single item does not stop another.
    pub has_open_request: bool,
}

/// What comes back with a removed customer, to show before restoring.
#[derive(Default)]
pub struct RestorationPreview {
    /// The open ones, which go back to the agenda.
    pub follow_ups: u64,
    /// Among them, the ones of the days before.
    pub late_follow_ups: u64,
    /// The ones in the lists with the same WhatsApp. They do not stop it.
    pub same_whatsapp: Vec<SameWhatsApp>,
}

pub struct SameWhatsApp {
    pub id: Uuid,
    pub name: String,
}

/// Where the departure of this person knows a customer who arrived in their individual account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrivedFrom {
    pub departure_id: Uuid,
    pub contact_id: Uuid,
}

#[async_trait]
pub trait PrivacyRepository: Send + Sync {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<Contact>, UseCaseError>;

    /// Before telling anything about the two: who may not merge them learns nothing. One in a held
    /// deal is refused first, whatever the origins.
    async fn refuse_other_origins(
        &self,
        scope: Scope,
        pair: [&Contact; 2],
    ) -> Result<(), UseCaseError>;

    async fn erase_kept_before(&self, limit: OffsetDateTime) -> Result<(), UseCaseError>;

    async fn merge(&self, merge: ContactMerge<'_>) -> Result<MergeResult, UseCaseError>;

    async fn export(
        &self,
        scope: Scope,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<ContactExport, UseCaseError>;

    /// Removed and not erased yet, the last one first. Without the merged ones.
    async fn list_removed(
        &self,
        scope: Scope,
        text: Option<&str>,
        page: PageRequest,
    ) -> Result<(Vec<RemovedContact>, u64), UseCaseError>;

    async fn preview_restoration(
        &self,
        scope: Scope,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<RestorationPreview, UseCaseError>;

    /// `NotFound` for one that is not removed, or no longer stored. `Refused`, with the reason, while something stops it.
    async fn restore(
        &self,
        scope: Scope,
        id: Uuid,
        now: OffsetDateTime,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// Then erasing takes a request, with time to contest.
    async fn takes_a_request(&self, scope: Scope, id: Uuid) -> Result<bool, UseCaseError>;

    /// Every one, also of a removed property.
    async fn list_rentals(&self, scope: Scope, id: Uuid)
    -> Result<Vec<PersonRental>, UseCaseError>;

    /// The removed ones too.
    async fn list_owned_properties(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError>;

    async fn preview_in_properties(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<PropertiesPreview, UseCaseError>;

    async fn list_shared_deals(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<SharedDeal>, UseCaseError>;

    /// Also the removed ones, whose data is still stored.
    async fn list_same_person(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<SamePerson>, UseCaseError>;

    /// Only what this person left, also of records merged into this one, and nothing of how the agency
    /// is now. None while a closed deal keeps the customer here.
    async fn list_arrived_from(
        &self,
        scope: Scope,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<ArrivedFrom>, UseCaseError>;

    /// `Conflict`, with nothing changed, when it would erase a property or an authorization that was not shown.
    async fn anonymize(
        &self,
        scope: Scope,
        id: Uuid,
        typed_name: &str,
        shown: &ShownToErase,
        now: OffsetDateTime,
        audit: ErasureAudit<'_>,
    ) -> Result<AnonymizeResult, UseCaseError>;
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_rental_keeps_the_person_until_5_years_after_it_ended() {
        let rental = |ends_on, ended_on| PersonRental {
            link: RentalLink::Party,
            property_id: Uuid::nil(),
            code: "IM-0042".into(),
            is_property_removed: false,
            has_left: false,
            ends_on,
            ended_on,
        };
        let today = date!(2026 - 12 - 01);
        let end = date!(2026 - 11 - 30);
        for (one, expected) in [
            (
                rental(None, None),
                Some(
                    "Esta pessoa está na locação em vigor do imóvel IM-0042. Os dados dela só podem ser apagados depois que a locação acabar.",
                ),
            ),
            (
                rental(Some(today), None),
                Some(
                    "Esta pessoa está na locação em vigor do imóvel IM-0042. Os dados dela só podem ser apagados depois que a locação acabar.",
                ),
            ),
            (
                rental(Some(end), None),
                Some(
                    "O prazo da locação do imóvel IM-0042 terminou em 30/11/2026, e não há registro de que ela acabou. Os dados dela só podem ser apagados depois que a locação acabar.",
                ),
            ),
            (rental(Some(end), Some(end)), None),
        ] {
            assert_eq!(one.refusal(today).as_deref(), expected);
            assert!(one.keeps_data(today));
        }
        for (link, expected) in [
            (
                RentalLink::LastOwner,
                "O imóvel IM-0042 está alugado e esta pessoa é a única proprietária. Os dados dela só podem ser apagados depois que a locação acabar.",
            ),
            (
                RentalLink::PaidLandlord,
                "Esta pessoa recebeu repasses da locação em vigor do imóvel IM-0042. Os dados dela só podem ser apagados depois que a locação acabar.",
            ),
        ] {
            let one = PersonRental {
                link,
                ..rental(None, None)
            };
            assert_eq!(one.refusal(today).as_deref(), Some(expected));
        }
        let ended = rental(None, Some(end));
        assert!(ended.keeps_data(date!(2031 - 11 - 29)));
        assert!(!ended.keeps_data(date!(2031 - 11 - 30)));
    }
}
