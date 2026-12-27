use async_trait::async_trait;
use shared_kernel::{Document, OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, DataBlock};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, Email, LeadSource, Origin, Ownership, WhatsApp,
};

pub const MATCH_LIMIT: usize = 5;
pub const CONTACT_IN_USE: &str = "Este cliente tem negócios ou arquivos, e o cadastro precisa ficar. Se ele está repetido, o titular ou um administrador pode unir os cadastros.";
/// To who may not read a rental.
pub const CONTACT_IS_HELD: &str =
    "Este cliente não pode ser removido agora. Peça a quem pode ver os documentos.";
pub const CONTACT_OWNS_PROPERTIES: &str =
    "Este cliente é proprietário de um imóvel. Tire o cliente do imóvel antes de remover.";
/// To who may not see the property that keeps the customer: the same for a rental and for an ownership.
pub const CONTACT_IS_KEPT: &str =
    "Este cliente não pode ser removido agora. Fale com o titular ou um administrador da conta.";

/// How much the refusal to remove says of the properties that keep a customer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalDetail {
    /// Which rental, and that the customer owns a property.
    Whole,
    /// That the customer owns a property, and nothing of a rental.
    WithoutRentals,
    /// Not even whether it is a rental or an ownership.
    Neutral,
}

#[derive(Clone, PartialEq, Eq)]
pub struct LabelTag {
    pub id: Uuid,
    pub name: String,
    pub color: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ContactRecord {
    pub contact: Contact,
    pub labels: Vec<LabelTag>,
    pub anonymized_on: Option<Date>,
    pub origin: Option<ContactOrigin>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ContactOrigin {
    pub ownership: Ownership,
    pub owner_member_id: Option<Uuid>,
    pub assignee_member_id: Option<Uuid>,
    pub changed_by_others: Vec<(DataBlock, OffsetDateTime)>,
    pub repeated: Option<Vec<RepeatedContact>>,
    pub open_request: Option<OpenOwnershipRequest>,
    /// The last day, and the person who left, while a deal of that departure holds the customer.
    pub hold: Option<(Date, Uuid)>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct OpenOwnershipRequest {
    pub id: Uuid,
    pub to: Ownership,
    pub requested_by: Uuid,
    pub reason: Option<String>,
    pub created_at: OffsetDateTime,
    pub can_answer: bool,
    pub can_cancel: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct RepeatedContact {
    pub id: Uuid,
    pub name: String,
    pub owner_member_id: Option<Uuid>,
    pub assignee_member_id: Option<Uuid>,
}

impl From<Origin> for ContactOrigin {
    fn from(origin: Origin) -> Self {
        Self {
            ownership: origin.ownership(),
            owner_member_id: origin.owner_member_id(),
            assignee_member_id: origin.registered_by(),
            changed_by_others: Vec::new(),
            repeated: None,
            open_request: None,
            hold: None,
        }
    }
}

pub struct ContactSummary {
    pub id: Uuid,
    pub contact_type: ContactType,
    pub name: String,
    pub whatsapp: WhatsApp,
    pub email: Option<Email>,
    pub profiles: Vec<ContactProfile>,
    pub labels: Vec<LabelTag>,
    pub first_contact_on: Date,
}

pub struct ContactMatch {
    pub id: Uuid,
    pub name: String,
    pub whatsapp: WhatsApp,
    pub email: Option<Email>,
    pub same_whatsapp: bool,
    pub same_email: bool,
    pub same_name: bool,
}

pub struct BirthdayContact {
    pub id: Uuid,
    pub name: String,
    pub whatsapp: WhatsApp,
    pub birth_date: Date,
    pub on: Date,
}

pub enum ContactTerm {
    Text(String),
    Identity {
        document: Option<Document>,
        whatsapp: Option<WhatsApp>,
    },
}

#[derive(Default)]
pub struct ContactFilter {
    pub term: Option<ContactTerm>,
    pub profile: Option<ContactProfile>,
    pub label_id: Option<Uuid>,
    pub source: Option<LeadSource>,
    /// Arrived from an agency, and the broker still has something to do about it.
    pub has_pending_arrival: bool,
    /// Referred somebody that the reader sees.
    pub has_made_referral: bool,
}

#[async_trait]
pub trait ContactRepository: Send + Sync {
    async fn register(
        &self,
        scope: Scope,
        contact: &Contact,
        origin: Option<Origin>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ContactRecord>, UseCaseError>;

    async fn find_anonymized(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Option<ContactRecord>, UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        before: &Contact,
        after: &Contact,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        scope: Scope,
        id: Uuid,
        detail: RefusalDetail,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn list(
        &self,
        scope: Scope,
        filter: &ContactFilter,
        page: PageRequest,
    ) -> Result<(Vec<ContactSummary>, u64), UseCaseError>;

    async fn list_matches(
        &self,
        scope: Scope,
        name: &str,
        whatsapp: &WhatsApp,
        email: Option<&Email>,
    ) -> Result<Vec<ContactMatch>, UseCaseError>;

    async fn list_birthdays(
        &self,
        scope: Scope,
        from: Date,
        to: Date,
        page: PageRequest,
    ) -> Result<(Vec<BirthdayContact>, u64), UseCaseError>;

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
