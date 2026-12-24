use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::Lead;

#[async_trait]
pub trait LeadRepository: Send + Sync {
    async fn find_by_id(&self, scope: Scope, id: Uuid) -> Result<Option<Lead>, UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        before: &Lead,
        after: &Lead,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
