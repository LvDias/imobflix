use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::Book;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookViewer {
    Owner,
    Member(Uuid),
}

#[async_trait]
pub trait BookRepository: Send + Sync {
    async fn find(
        &self,
        workspace_id: Uuid,
        viewer: BookViewer,
        id: Uuid,
    ) -> Result<Option<Book>, UseCaseError>;

    async fn list(&self, workspace_id: Uuid, viewer: BookViewer)
    -> Result<Vec<Book>, UseCaseError>;
}
