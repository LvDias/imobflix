use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::Template;

pub const MAX_TEMPLATES: i64 = 20;

/// The templates that the accounts made. Each one is read and written only with its account.
#[async_trait]
pub trait TemplateRepository: Send + Sync {
    /// By name.
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Template>, UseCaseError>;

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Template>, UseCaseError>;

    /// Refused with `MAX_TEMPLATES`, and a validation error on `name` for one that the account already has.
    async fn create(&self, template: &Template, event: &OutboxEvent) -> Result<(), UseCaseError>;

    /// A conflict when it is not the version right after the stored one.
    async fn update(&self, template: &Template, event: &OutboxEvent) -> Result<(), UseCaseError>;

    /// A conflict when the stored one has another version.
    async fn delete(&self, template: &Template, event: &OutboxEvent) -> Result<(), UseCaseError>;
}

/// The same words of every implementation.
pub fn full() -> UseCaseError {
    UseCaseError::Refused("Você já tem 20 modelos. Apague um para criar outro.".into())
}

pub fn name_taken() -> UseCaseError {
    UseCaseError::validation("name", "Você já tem um modelo com este nome.")
}

pub fn changed_meanwhile() -> UseCaseError {
    UseCaseError::Conflict("site_template".into())
}
