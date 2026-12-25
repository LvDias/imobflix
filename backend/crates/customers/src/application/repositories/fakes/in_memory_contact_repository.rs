use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{Document, OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::repositories::traits::{
    BirthdayContact, CONTACT_IN_USE, ContactFilter, ContactMatch, ContactRecord, ContactRepository,
    ContactSummary, ContactTerm, MATCH_LIMIT, RefusalDetail,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::Contact;
use crate::enterprise::value_objects::{Email, Origin, WhatsApp, birthday};

#[derive(Default)]
pub struct InMemoryContactRepository {
    contacts: Mutex<Vec<Contact>>,
    in_use: Mutex<Vec<Uuid>>,
    audits: Mutex<Vec<OutboxEvent>>,
    pub fails_to_audit: bool,
    pub anonymized: Option<ContactRecord>,
}

impl InMemoryContactRepository {
    pub fn with(self, contact: &Contact) -> Self {
        self.contacts.lock().unwrap().push(contact.clone());
        self
    }

    pub fn attach_deal(&self, id: Uuid) {
        self.in_use.lock().unwrap().push(id);
    }

    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.audits.lock().unwrap().clone()
    }

    pub fn stored(&self) -> Vec<Contact> {
        self.contacts.lock().unwrap().clone()
    }

    fn of(&self, workspace_id: Uuid) -> Vec<Contact> {
        let mut contacts = self.stored();
        contacts.retain(|contact| contact.workspace_id() == workspace_id);
        contacts.sort_by_key(|contact| (contact.data().name.to_lowercase(), contact.id()));
        contacts
    }

    fn audit(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        if self.fails_to_audit {
            return Err(UseCaseError::Internal("audit".into()));
        }
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }

    fn document_is_free(&self, contact: &Contact) -> Result<(), UseCaseError> {
        let taken = contact.data().document.is_some()
            && self.of(contact.workspace_id()).iter().any(|other| {
                other.id() != contact.id() && other.data().document == contact.data().document
            });
        if taken {
            return Err(UseCaseError::validation("document", "taken"));
        }
        Ok(())
    }
}

fn page_of<T>(items: Vec<T>, page: PageRequest) -> (Vec<T>, u64) {
    let total = items.len() as u64;
    let items = items
        .into_iter()
        .skip(page.offset() as usize)
        .take(page.limit() as usize)
        .collect();
    (items, total)
}

fn matches_term(contact: &Contact, term: &ContactTerm) -> bool {
    let data = contact.data();
    match term {
        ContactTerm::Text(text) => data.name.to_lowercase().contains(&text.to_lowercase()),
        ContactTerm::Identity { document, whatsapp } => {
            let number = |document: &Option<Document>| {
                document.as_ref().map(|value| value.number().to_string())
            };
            (document.is_some() && number(document) == number(&data.document))
                || whatsapp.as_ref() == Some(&data.whatsapp)
        }
    }
}

#[async_trait]
impl ContactRepository for InMemoryContactRepository {
    async fn register(
        &self,
        _: Scope,
        contact: &Contact,
        _origin: Option<Origin>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.document_is_free(contact)?;
        self.audit(audit)?;
        self.contacts.lock().unwrap().push(contact.clone());
        Ok(())
    }

    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ContactRecord>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self
            .of(workspace_id)
            .into_iter()
            .find(|contact| contact.id() == id)
            .map(|contact| ContactRecord {
                contact,
                labels: Vec::new(),
                anonymized_on: None,
                origin: None,
            }))
    }

    async fn find_anonymized(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Option<ContactRecord>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let anonymized = self.anonymized.as_ref().filter(|record| {
            record.contact.workspace_id() == workspace_id && record.contact.id() == id
        });
        Ok(anonymized.cloned())
    }

    async fn update(
        &self,
        _scope: Scope,
        before: &Contact,
        after: &Contact,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.document_is_free(after)?;
        let mut contacts = self.contacts.lock().unwrap();
        let stored = contacts
            .iter_mut()
            .find(|contact| contact.id() == before.id() && contact.version() == before.version())
            .ok_or_else(|| UseCaseError::Conflict("contact".into()))?;
        self.audit(audit)?;
        *stored = after.clone();
        Ok(())
    }

    async fn remove(
        &self,
        scope: Scope,
        id: Uuid,
        _: RefusalDetail,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        if self.in_use.lock().unwrap().contains(&id) {
            return Err(UseCaseError::Refused(CONTACT_IN_USE.into()));
        }
        self.audit(audit)?;
        self.contacts
            .lock()
            .unwrap()
            .retain(|contact| contact.workspace_id() != workspace_id || contact.id() != id);
        Ok(())
    }

    async fn list(
        &self,
        scope: Scope,
        filter: &ContactFilter,
        page: PageRequest,
    ) -> Result<(Vec<ContactSummary>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let found = self
            .of(workspace_id)
            .into_iter()
            .filter(|contact| {
                let data = contact.data();
                filter
                    .term
                    .as_ref()
                    .is_none_or(|term| matches_term(contact, term))
                    && filter
                        .profile
                        .is_none_or(|profile| data.profiles.contains(&profile))
                    && filter
                        .source
                        .is_none_or(|source| data.source == Some(source))
                    && filter.label_id.is_none()
            })
            .map(|contact| {
                let data = contact.data().clone();
                ContactSummary {
                    id: contact.id(),
                    contact_type: data.contact_type,
                    name: data.name,
                    whatsapp: data.whatsapp,
                    email: data.email,
                    profiles: data.profiles,
                    labels: Vec::new(),
                    first_contact_on: data.first_contact_on,
                }
            })
            .collect();
        Ok(page_of(found, page))
    }

    async fn list_matches(
        &self,
        scope: Scope,
        name: &str,
        whatsapp: &WhatsApp,
        email: Option<&Email>,
    ) -> Result<Vec<ContactMatch>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self
            .of(workspace_id)
            .into_iter()
            .map(|contact| {
                let data = contact.data().clone();
                ContactMatch {
                    id: contact.id(),
                    same_whatsapp: data.whatsapp == *whatsapp,
                    same_email: email.is_some() && data.email.as_ref() == email,
                    same_name: data.name.to_lowercase() == name.to_lowercase(),
                    name: data.name,
                    whatsapp: data.whatsapp,
                    email: data.email,
                }
            })
            .filter(|found| found.same_whatsapp || found.same_email || found.same_name)
            .take(MATCH_LIMIT)
            .collect())
    }

    async fn list_birthdays(
        &self,
        scope: Scope,
        from: Date,
        to: Date,
        page: PageRequest,
    ) -> Result<(Vec<BirthdayContact>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut found: Vec<BirthdayContact> = self
            .of(workspace_id)
            .into_iter()
            .filter_map(|contact| {
                let data = contact.data().clone();
                let birth_date = data.birth_date?;
                let on = [from.year(), from.year() + 1]
                    .map(|year| birthday::in_year(birth_date, year))
                    .into_iter()
                    .find(|on| *on >= from)?;
                (on <= to && on > birth_date).then_some(BirthdayContact {
                    id: contact.id(),
                    name: data.name,
                    whatsapp: data.whatsapp,
                    birth_date,
                    on,
                })
            })
            .collect();
        found.sort_by_key(|contact| contact.on);
        Ok(page_of(found, page))
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        self.audit(audit)
    }
}
