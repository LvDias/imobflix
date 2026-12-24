use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::Document;

pub const MAX_DOCUMENTS: i64 = 50;

#[async_trait]
pub trait DocumentRepository: Send + Sync {
    /// Newest first. `NotFound` when the property is not here or was removed.
    async fn list(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Vec<Document>, UseCaseError>;
    async fn check_room(&self, document: &Document) -> Result<(), UseCaseError>;
    async fn register(&self, document: &Document, audit: OutboxEvent) -> Result<(), UseCaseError>;
    async fn remove(&self, document: &Document, audit: OutboxEvent) -> Result<(), UseCaseError>;
    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError>;
    async fn keys_in_use(&self, workspace_id: Uuid) -> Result<HashSet<String>, UseCaseError>;
}
