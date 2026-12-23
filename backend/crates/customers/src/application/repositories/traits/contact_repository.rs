use async_trait::async_trait;
use shared_kernel::{Document, OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{ContactProfile, ContactType, Email, LeadSource, WhatsApp};

pub const MATCH_LIMIT: usize = 5;
pub const CONTACT_IN_USE: &str = "Este cliente tem negócios ou arquivos e não pode ser removido.";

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
}

#[async_trait]
pub trait ContactRepository: Send + Sync {
    async fn register(&self, contact: &Contact, audit: OutboxEvent) -> Result<(), UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContactRecord>, UseCaseError>;

    async fn find_anonymized(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContactRecord>, UseCaseError>;

    async fn update(
        &self,
        before: &Contact,
        after: &Contact,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        filter: &ContactFilter,
        page: PageRequest,
    ) -> Result<(Vec<ContactSummary>, u64), UseCaseError>;

    async fn list_matches(
        &self,
        workspace_id: Uuid,
        name: &str,
        whatsapp: &WhatsApp,
        email: Option<&Email>,
    ) -> Result<Vec<ContactMatch>, UseCaseError>;

    async fn list_birthdays(
        &self,
        workspace_id: Uuid,
        from: Date,
        to: Date,
        page: PageRequest,
    ) -> Result<(Vec<BirthdayContact>, u64), UseCaseError>;

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
