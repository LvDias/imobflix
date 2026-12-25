use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::ContactDocument;

pub const MAX_DOCUMENTS: i64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentOwner {
    Contact(Uuid),
    Deal(Uuid),
}

#[async_trait]
pub trait ContactDocumentRepository: Send + Sync {
    async fn check_room(
        &self,
        scope: Scope,
        document: &ContactDocument,
    ) -> Result<(), UseCaseError>;

    async fn register(
        &self,
        scope: Scope,
        document: &ContactDocument,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ContactDocument>, UseCaseError>;

    async fn list(
        &self,
        scope: Scope,
        owner: DocumentOwner,
    ) -> Result<Vec<ContactDocument>, UseCaseError>;

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError>;

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;

    /// Every account that may have a file, the ones erased whole included.
    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError>;

    /// Who left an agency: an arrival that failed may leave a file in an account without any customer.
    async fn departed_user_ids(&self) -> Result<Vec<Uuid>, UseCaseError>;

    async fn keys_in_use(
        &self,
        workspace_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError>;
}
