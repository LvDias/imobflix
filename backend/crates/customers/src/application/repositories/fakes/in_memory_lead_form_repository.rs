use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{LeadFormRepository, ListedLeadForm};
use crate::application::scope::Scope;
use crate::enterprise::entities::LeadForm;

#[derive(Default)]
pub struct InMemoryLeadFormRepository {
    forms: Mutex<Vec<LeadForm>>,
    of_broker_sites: Mutex<Vec<Uuid>>,
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryLeadFormRepository {
    pub fn with(self, form: LeadForm) -> Self {
        self.forms.lock().unwrap().push(form);
        self
    }

    fn is_of_broker_site(&self, form: &LeadForm) -> bool {
        self.of_broker_sites.lock().unwrap().contains(&form.id())
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    fn find(&self, matching: impl Fn(&LeadForm) -> bool) -> Option<LeadForm> {
        let forms = self.forms.lock().unwrap();
        forms.iter().find(|form| matching(form)).cloned()
    }
}

#[async_trait]
impl LeadFormRepository for InMemoryLeadFormRepository {
    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<LeadForm>, UseCaseError> {
        Ok(self
            .find(|form| form.workspace_id() == workspace_id && form.id() == id)
            .filter(|form| !self.is_of_broker_site(form)))
    }

    async fn find_by_key(&self, key: Uuid) -> Result<Option<LeadForm>, UseCaseError> {
        Ok(self
            .find(|form| form.key() == key)
            .filter(|form| !self.is_of_broker_site(form)))
    }

    async fn find_of_broker_site(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<LeadForm>, UseCaseError> {
        Ok(self.find(|form| form.workspace_id() == workspace_id && self.is_of_broker_site(form)))
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        _page: PageRequest,
    ) -> Result<(Vec<ListedLeadForm>, u64), UseCaseError> {
        let forms = self.forms.lock().unwrap();
        let own =
            |form: &&LeadForm| form.workspace_id() == workspace_id && !self.is_of_broker_site(form);
        let listed = |form: &LeadForm| ListedLeadForm {
            form: form.clone(),
            has_old_code: false,
        };
        let forms: Vec<_> = forms.iter().filter(own).map(listed).collect();
        let total = forms.len() as u64;
        Ok((forms, total))
    }

    async fn insert(
        &self,
        _: Scope,
        form: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.forms.lock().unwrap().push(form.clone());
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }

    async fn insert_of_broker_site(
        &self,
        scope: Scope,
        form: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        if self
            .find_of_broker_site(form.workspace_id())
            .await?
            .is_some()
        {
            return Err(UseCaseError::Conflict("lead_form".into()));
        }
        self.of_broker_sites.lock().unwrap().push(form.id());
        self.insert(scope, form, event).await
    }

    async fn update(
        &self,
        _: Scope,
        before: &LeadForm,
        after: &LeadForm,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut forms = self.forms.lock().unwrap();
        let stored = forms
            .iter_mut()
            .find(|form| *form == before)
            .ok_or_else(|| UseCaseError::Conflict("lead_form".into()))?;
        *stored = after.clone();
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
