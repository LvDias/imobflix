use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{ContractTemplateRepository, ListedTemplate};
use crate::application::scope::Scope;
use crate::enterprise::entities::{ContractTemplate, MAX_TEMPLATES, template_limit_reached};

struct Saved {
    workspace_id: Uuid,
    action_id: Uuid,
    template: Option<ContractTemplate>,
}

#[derive(Default)]
pub struct InMemoryContractTemplateRepository {
    rows: Mutex<Vec<Saved>>,
    audits: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryContractTemplateRepository {
    pub fn with(self, workspace_id: Uuid, template: &ContractTemplate) -> Self {
        self.rows.lock().unwrap().push(Saved {
            workspace_id,
            action_id: Uuid::now_v7(),
            template: Some(template.clone()),
        });
        self
    }

    pub fn audits(&self) -> Vec<OutboxEvent> {
        self.audits.lock().unwrap().clone()
    }

    fn of(&self, workspace_id: Uuid) -> Vec<ContractTemplate> {
        let rows = self.rows.lock().unwrap();
        rows.iter()
            .filter(|row| row.workspace_id == workspace_id)
            .filter_map(|row| row.template.clone())
            .collect()
    }

    fn change(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        after: Option<&ContractTemplate>,
        audit: OutboxEvent,
    ) -> bool {
        let mut rows = self.rows.lock().unwrap();
        let row = rows.iter_mut().find(|row| {
            row.workspace_id == workspace_id
                && row.template.as_ref().is_some_and(|saved| {
                    saved.id() == id
                        && after.is_none_or(|after| after.version() == saved.version() + 1)
                })
        });
        let Some(row) = row else { return false };
        row.template = after.cloned();
        self.audits.lock().unwrap().push(audit);
        true
    }
}

#[async_trait]
impl ContractTemplateRepository for InMemoryContractTemplateRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<ListedTemplate>, UseCaseError> {
        let mut templates = self.of(workspace_id);
        templates.sort_by_key(|template| (template.name().to_lowercase(), template.id()));
        let listed = templates.iter().map(|template| ListedTemplate {
            id: template.id(),
            name: template.name().to_string(),
            kind: template.kind(),
        });
        Ok(listed.collect())
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractTemplate>, UseCaseError> {
        let templates = self.of(workspace_id);
        Ok(templates.into_iter().find(|template| template.id() == id))
    }

    async fn register(
        &self,
        scope: Scope,
        template: &ContractTemplate,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<ContractTemplate, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let total = self.of(workspace_id).len();
        let mut rows = self.rows.lock().unwrap();
        let earlier = rows
            .iter()
            .find(|row| (row.workspace_id, row.action_id) == (workspace_id, action_id));
        if let Some(earlier) = earlier {
            let saved = earlier.template.clone();
            return saved.ok_or(UseCaseError::NotFound("contract_template"));
        }
        if total >= MAX_TEMPLATES {
            return Err(template_limit_reached());
        }
        rows.push(Saved {
            workspace_id,
            action_id,
            template: Some(template.clone()),
        });
        self.audits.lock().unwrap().push(audit);
        Ok(template.clone())
    }

    async fn update(
        &self,
        scope: Scope,
        after: &ContractTemplate,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.change(scope.workspace_id(), after.id(), Some(after), audit)
            .then_some(())
            .ok_or_else(|| UseCaseError::Conflict("contract_template".into()))
    }

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError> {
        self.change(scope.workspace_id(), id, None, audit)
            .then_some(())
            .ok_or(UseCaseError::NotFound("contract_template"))
    }
}
