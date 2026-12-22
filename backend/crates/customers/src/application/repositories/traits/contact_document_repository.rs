use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::ContactDocument;

pub const MAX_DOCUMENTS: i64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentOwner {
    Contact(Uuid),
    Deal(Uuid),
}

#[async_trait]
pub trait ContactDocumentRepository: Send + Sync {
    async fn check_room(&self, document: &ContactDocument) -> Result<(), UseCaseError>;

    async fn register(
        &self,
        document: &ContactDocument,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContactDocument>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        owner: DocumentOwner,
    ) -> Result<Vec<ContactDocument>, UseCaseError>;

    async fn remove(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError>;

    async fn keys_in_use(
        &self,
        workspace_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError>;
}
