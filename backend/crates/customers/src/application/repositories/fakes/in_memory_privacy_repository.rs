use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{
    AnonymizeResult, ArrivedFrom, ContactExport, ContactMerge, Erased, ErasureAudit, MergeResult,
    OwnedProperty, PersonRental, PrivacyRepository, PropertiesPreview, RemovedContact,
    RestorationPreview, SamePerson, SharedDeal, ShownToErase,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::Contact;

#[derive(Default)]
pub struct InMemoryPrivacyRepository {
    contacts: Mutex<Vec<Contact>>,
    events: Mutex<Vec<OutboxEvent>>,
    pub has_other_origins: bool,
    pub refuses_merge: Option<MergeResult>,
    pub refuses_erasure: Option<AnonymizeResult>,
    pub erased: Erased,
    pub rentals: Vec<PersonRental>,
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

    async fn refuse_other_origins(
        &self,
        _scope: Scope,
        _pair: [&Contact; 2],
    ) -> Result<(), UseCaseError> {
        if self.has_other_origins {
            return Err(UseCaseError::Refused("Mantenha os dois.".into()));
        }
        Ok(())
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
        self.events.lock().unwrap().extend((merge.audit)(None)?);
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
            referral: None,
            referrals_made: Vec::new(),
            property_referrals: Vec::new(),
            property_referrals_made: Vec::new(),
            property_search: None,
            kept_values: Vec::new(),
            ownership_requests: Vec::new(),
            erasure_requests: Vec::new(),
            previous_contacts: Vec::new(),
            contact,
            merged_contacts: Vec::new(),
            labels: Vec::new(),
            leads: Vec::new(),
            consents: Vec::new(),
            deals: Vec::new(),
            activities: Vec::new(),
            follow_ups: Vec::new(),
            documents: Vec::new(),
            files_of_removed_deals: 0,
            properties: Vec::new(),
            closings_as_owner: Vec::new(),
            property_authorizations: Vec::new(),
            rentals: Vec::new(),
            rental_transfers: Vec::new(),
        })
    }

    async fn list_removed(
        &self,
        scope: Scope,
        text: Option<&str>,
        _page: PageRequest,
    ) -> Result<(Vec<RemovedContact>, u64), UseCaseError> {
        let removed: Vec<RemovedContact> = self
            .contacts()
            .into_iter()
            .filter(|contact| contact.workspace_id() == scope.workspace_id())
            .filter(|contact| text.is_none_or(|text| contact.data().name.contains(text)))
            .map(|contact| RemovedContact {
                id: contact.id(),
                name: contact.data().name.clone(),
                whatsapp_last_digits: None,
                removed_at: OffsetDateTime::UNIX_EPOCH,
                takes_a_request: false,
                has_open_request: false,
            })
            .collect();
        let total = removed.len() as u64;
        Ok((removed, total))
    }

    async fn preview_restoration(
        &self,
        scope: Scope,
        id: Uuid,
        _now: OffsetDateTime,
    ) -> Result<RestorationPreview, UseCaseError> {
        self.require(scope.workspace_id(), id)?;
        Ok(RestorationPreview::default())
    }

    async fn restore(
        &self,
        scope: Scope,
        id: Uuid,
        _now: OffsetDateTime,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.require(scope.workspace_id(), id)?;
        self.events.lock().unwrap().push(audit);
        self.contacts
            .lock()
            .unwrap()
            .retain(|contact| contact.id() != id);
        Ok(())
    }

    async fn takes_a_request(&self, _: Scope, _: Uuid) -> Result<bool, UseCaseError> {
        Ok(false)
    }

    async fn list_rentals(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<PersonRental>, UseCaseError> {
        self.require(scope.workspace_id(), id)?;
        Ok(self.rentals.clone())
    }

    async fn list_owned_properties(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError> {
        self.require(scope.workspace_id(), id)?;
        Ok(Vec::new())
    }

    async fn preview_in_properties(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<PropertiesPreview, UseCaseError> {
        self.require(scope.workspace_id(), id)?;
        Ok(PropertiesPreview::default())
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
            has_left: false,
        }])
    }

    async fn list_same_person(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<SamePerson>, UseCaseError> {
        self.require(scope.workspace_id(), id)?;
        Ok(Vec::new())
    }

    async fn list_arrived_from(
        &self,
        _: Scope,
        _: Uuid,
        _: Uuid,
        _: OffsetDateTime,
    ) -> Result<Vec<ArrivedFrom>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn anonymize(
        &self,
        scope: Scope,
        id: Uuid,
        typed_name: &str,
        shown: &ShownToErase,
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
        self.erased.require_shown(shown)?;
        self.events.lock().unwrap().push(audit(&self.erased)?);
        self.contacts
            .lock()
            .unwrap()
            .retain(|contact| contact.id() != id);
        Ok(AnonymizeResult::Anonymized(Box::new(self.erased.clone())))
    }
}
