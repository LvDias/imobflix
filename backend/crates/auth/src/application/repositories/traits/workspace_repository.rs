use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Member, Workspace};

#[async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn insert(
        &self,
        workspace: &Workspace,
        owner: &Member,
        events: &[OutboxEvent],
    ) -> Result<bool, UseCaseError>;

    async fn find_by_id(&self, id: Uuid) -> Result<Option<Workspace>, UseCaseError>;
}
