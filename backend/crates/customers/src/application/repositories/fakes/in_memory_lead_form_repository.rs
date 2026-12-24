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
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryLeadFormRepository {
    pub fn with(self, form: LeadForm) -> Self {
        self.forms.lock().unwrap().push(form);
        self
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
        Ok(self.find(|form| form.workspace_id() == workspace_id && form.id() == id))
    }

    async fn find_by_key(&self, key: Uuid) -> Result<Option<LeadForm>, UseCaseError> {
        Ok(self.find(|form| form.key() == key))
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        _page: PageRequest,
    ) -> Result<(Vec<ListedLeadForm>, u64), UseCaseError> {
        let forms = self.forms.lock().unwrap();
        let own = |form: &&LeadForm| form.workspace_id() == workspace_id;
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
