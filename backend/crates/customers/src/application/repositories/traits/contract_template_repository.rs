use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::ContractTemplate;
use crate::enterprise::value_objects::TemplateKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTemplate {
    pub id: Uuid,
    pub name: String,
    pub kind: TemplateKind,
}

#[async_trait]
pub trait ContractTemplateRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<ListedTemplate>, UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractTemplate>, UseCaseError>;

    /// Answers with what is saved: this one, or the one that an earlier request with the same `action_id` saved.
    async fn register(
        &self,
        scope: Scope,
        template: &ContractTemplate,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<ContractTemplate, UseCaseError>;

    /// Refused with a conflict when what is saved is not the version before `after`.
    async fn update(
        &self,
        scope: Scope,
        after: &ContractTemplate,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// Erases the name and the text too.
    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
