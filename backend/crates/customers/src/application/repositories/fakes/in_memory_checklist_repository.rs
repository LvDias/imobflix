use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::ChecklistRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::{ChecklistItem, MAX_CHECKLIST_ITEMS, checklist_limit_reached};

pub struct InMemoryChecklistRepository {
    workspace_id: Uuid,
    deal_id: Uuid,
    items: Mutex<Vec<ChecklistItem>>,
    audits: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryChecklistRepository {
    pub fn new(workspace_id: Uuid, deal_id: Uuid, items: &[ChecklistItem]) -> Self {
        Self {
            workspace_id,
            deal_id,
            items: Mutex::new(items.to_vec()),
            audits: Mutex::default(),
        }
    }

    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.audits.lock().unwrap().clone()
    }

    pub fn texts(&self) -> Vec<String> {
        let items = self.items.lock().unwrap();
        items.iter().map(|item| item.text().to_string()).collect()
    }
}

#[async_trait]
impl ChecklistRepository for InMemoryChecklistRepository {
    async fn list(
        &self,
        scope: Scope,
        deal_id: Uuid,
    ) -> Result<Option<Vec<ChecklistItem>>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let found = (workspace_id, deal_id) == (self.workspace_id, self.deal_id);
        Ok(found.then(|| self.items.lock().unwrap().clone()))
    }

    async fn register(
        &self,
        _scope: Scope,
        item: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        if (item.workspace_id(), item.deal_id()) != (self.workspace_id, self.deal_id) {
            return Err(UseCaseError::NotFound("deal"));
        }
        let mut items = self.items.lock().unwrap();
        if items.len() >= MAX_CHECKLIST_ITEMS {
            return Err(checklist_limit_reached());
        }
        let end = items.len();
        items.insert(index.unwrap_or(end).min(end), item.clone());
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }

    async fn update(
        &self,
        _scope: Scope,
        before: &ChecklistItem,
        after: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut items = self.items.lock().unwrap();
        let current = items
            .iter()
            .position(|item| item == before)
            .ok_or_else(|| UseCaseError::Conflict("checklist item".into()))?;
        items.remove(current);
        let end = items.len();
        items.insert(index.unwrap_or(current).min(end), after.clone());
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }

    async fn remove(
        &self,
        _scope: Scope,
        item: &ChecklistItem,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut items = self.items.lock().unwrap();
        items.retain(|other| other.id() != item.id());
        self.audits.lock().unwrap().push(audit);
        Ok(())
    }
}
