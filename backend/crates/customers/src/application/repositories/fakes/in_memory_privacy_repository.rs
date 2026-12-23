use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{
    AnonymizeResult, ContactExport, ContactMerge, Erased, ErasureAudit, MergeResult,
    PrivacyRepository, SharedDeal,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::Contact;

#[derive(Default)]
pub struct InMemoryPrivacyRepository {
    contacts: Mutex<Vec<Contact>>,
    events: Mutex<Vec<OutboxEvent>>,
    pub refuses_merge: Option<MergeResult>,
    pub refuses_erasure: Option<AnonymizeResult>,
    pub erased: Erased,
}

impl InMemoryPrivacyRepository {
    pub fn with(self, contact: &Contact) -> Self {
        self.contacts.lock().unwrap().push(contact.clone());
        self
    }

    pub fn contacts(&self) -> Vec<Contact> {
        self.contacts.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    fn require(&self, workspace_id: Uuid, id: Uuid) -> Result<Contact, UseCaseError> {
        self.contacts()
            .into_iter()
            .find(|contact| contact.workspace_id() == workspace_id && contact.id() == id)
            .ok_or(UseCaseError::NotFound("contact"))
    }
}

#[async_trait]
impl PrivacyRepository for InMemoryPrivacyRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<Contact>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self.require(workspace_id, id).ok())
    }

    async fn erase_kept_before(&self, _limit: OffsetDateTime) -> Result<(), UseCaseError> {
        Ok(())
    }

    async fn merge(&self, merge: ContactMerge<'_>) -> Result<MergeResult, UseCaseError> {
        if let Some(refusal) = &self.refuses_merge {
            return Ok(refusal.clone());
        }
        let mut contacts = self.contacts.lock().unwrap();
        contacts.retain(|contact| ![merge.before.id(), merge.removed.id()].contains(&contact.id()));
        contacts.push(merge.after.clone());
        self.events.lock().unwrap().extend_from_slice(merge.events);
        Ok(MergeResult::Merged)
    }

    async fn export(
        &self,
        scope: Scope,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<ContactExport, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let contact = self.require(workspace_id, id)?;
        self.events.lock().unwrap().push(audit);
        Ok(ContactExport {
            kept_values: Vec::new(),
            contact,
            merged_contacts: Vec::new(),
            labels: Vec::new(),
            leads: Vec::new(),
            consents: Vec::new(),
            deals: Vec::new(),
            activities: Vec::new(),
            follow_ups: Vec::new(),
            documents: Vec::new(),
        })
    }

    async fn list_shared_deals(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<SharedDeal>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        self.require(workspace_id, id)?;
        Ok(vec![SharedDeal {
            id,
            property_title: None,
            is_removed: false,
        }])
    }

    async fn anonymize(
        &self,
        scope: Scope,
        id: Uuid,
        typed_name: &str,
        _now: OffsetDateTime,
        audit: ErasureAudit<'_>,
    ) -> Result<AnonymizeResult, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let contact = self.require(workspace_id, id)?;
        if let Some(refusal) = &self.refuses_erasure {
            return Ok(refusal.clone());
        }
        if contact.data().name.to_lowercase() != typed_name.to_lowercase() {
            return Ok(AnonymizeResult::OtherName);
        }
        self.events.lock().unwrap().push(audit(&self.erased)?);
        self.contacts
            .lock()
            .unwrap()
            .retain(|contact| contact.id() != id);
        Ok(AnonymizeResult::Anonymized(self.erased.clone()))
    }
}
