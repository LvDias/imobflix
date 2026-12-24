use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::{ContactConsent, LabelTag};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Contact, ContactDocument, DataBlock, Deal, ErasureStatus, ErasureTarget, Lead, PreviousContact,
    RequestStatus,
};
use crate::enterprise::value_objects::Ownership;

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
    /// For the caller to delete after the commit.
    pub storage_keys: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Erased {
    /// The ones that nobody else owned.
    pub property_ids: Vec<Uuid>,
    /// The ones that nobody else gave.
    pub authorization_ids: Vec<Uuid>,
    pub deal_ids: Vec<Uuid>,
    pub contact_document_ids: Vec<Uuid>,
    pub storage_keys: Vec<String>,
    /// The other open requests about the customer, which ended with it.
    pub erasure_request_ids: Vec<Uuid>,
}

/// What the preview said that would be erased, as who asks saw it.
#[derive(Debug, Clone, Default)]
pub struct ShownToErase {
    pub property_ids: Vec<Uuid>,
    pub authorization_ids: Vec<Uuid>,
}

impl Erased {
    /// Who asked did not see that one more goes, and it does not come back.
    pub fn require_shown(&self, shown: &ShownToErase) -> Result<(), UseCaseError> {
        let was_shown =
            |erased: &[Uuid], shown: &[Uuid]| erased.iter().all(|id| shown.contains(id));
        if was_shown(&self.property_ids, &shown.property_ids)
            && was_shown(&self.authorization_ids, &shown.authorization_ids)
        {
            return Ok(());
        }
        Err(UseCaseError::Conflict(
            "properties or authorizations changed since the preview".into(),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnonymizeResult {
    Anonymized(Erased),
    OtherName,
    Retained {
        closed_on: Date,
        /// They owned the property of that deal.
        as_owner: bool,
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
    pub has_other_owners: bool,
}

/// Of a property, and still stored after the person is anonymized, because it is of others too.
pub struct KeptPropertyFile {
    pub property_id: Uuid,
    pub code: String,
    pub is_removed: bool,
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
    pub count: i64,
}

/// The authorizations of a property that the person gave.
pub struct PropertyAuthorizations {
    pub property_id: Uuid,
    pub code: String,
    pub is_removed: bool,
    pub ids: Vec<Uuid>,
    pub signed_files: i64,
}

/// What anonymizing a person does in the properties they own or authorized.
#[derive(Default)]
pub struct PropertiesPreview {
    /// To be reviewed by hand, as the photos.
    pub kept_files: Vec<KeptPropertyFile>,
    pub kept_photos: Vec<KeptPropertyPhotos>,
    /// Given with somebody else.
    pub kept_authorizations: Vec<PropertyAuthorizations>,
    /// Given only by the person, also for a property they do not own.
    pub erased_authorizations: Vec<PropertyAuthorizations>,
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
}

/// Another record with the same document. Nobody erases it together.
pub struct SamePerson {
    pub id: Uuid,
    pub name: String,
    pub is_removed: bool,
}

pub struct ExportedDeal {
    pub deal: Deal,
    pub stage: String,
    pub is_only_person: bool,
    pub checklist: Vec<Exported<(String, bool)>>,
}

pub struct ExportedActivity {
    pub kind: String,
    pub deal_id: Option<Uuid>,
    pub occurred_at: OffsetDateTime,
    pub text: Option<String>,
    pub amount_cents: Option<i64>,
}

pub struct ExportedFollowUp {
    pub action: String,
    pub deal_id: Option<Uuid>,
    pub due_on: Date,
    pub due_time: Option<Time>,
    pub completed_at: Option<OffsetDateTime>,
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

    /// Then erasing takes a request, with time to contest.
    async fn takes_a_request(&self, scope: Scope, id: Uuid) -> Result<bool, UseCaseError>;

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
