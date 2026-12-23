use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Member, Workspace};
use crate::enterprise::value_objects::WorkspaceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceInsertion {
    Inserted,
    DocumentTaken,
    AlreadyMember,
}

#[async_trait]
pub trait WorkspaceRepository: Send + Sync {
    async fn insert(
        &self,
        workspace: &Workspace,
        owner: &Member,
        session_id: Uuid,
        events: &[OutboxEvent],
    ) -> Result<WorkspaceInsertion, UseCaseError>;

    async fn find_by_id(&self, id: Uuid) -> Result<Option<Workspace>, UseCaseError>;

    async fn find_owned(
        &self,
        user_id: Uuid,
        kind: WorkspaceKind,
    ) -> Result<Option<Workspace>, UseCaseError>;
}
