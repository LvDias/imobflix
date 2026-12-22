use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Funnel, Stage};

#[async_trait]
pub trait StageRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError>;

    async fn save(
        &self,
        before: &Funnel,
        after: &Funnel,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError>;
}
