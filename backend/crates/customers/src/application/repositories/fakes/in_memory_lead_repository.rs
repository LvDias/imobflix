use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::LeadRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::Lead;

#[derive(Default)]
pub struct InMemoryLeadRepository {
    leads: Mutex<Vec<Lead>>,
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryLeadRepository {
    pub fn with(self, lead: Lead) -> Self {
        self.leads.lock().unwrap().push(lead);
        self
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }
}

#[async_trait]
impl LeadRepository for InMemoryLeadRepository {
    async fn find_by_id(&self, scope: Scope, id: Uuid) -> Result<Option<Lead>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let leads = self.leads.lock().unwrap();
        let found = |lead: &&Lead| lead.workspace_id() == workspace_id && lead.id() == id;
        Ok(leads.iter().find(found).cloned())
    }

    async fn update(
        &self,
        _: Scope,
        before: &Lead,
        after: &Lead,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut leads = self.leads.lock().unwrap();
        let stored = leads
            .iter_mut()
            .find(|lead| *lead == before)
            .ok_or_else(|| UseCaseError::Conflict("lead".into()))?;
        *stored = after.clone();
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
