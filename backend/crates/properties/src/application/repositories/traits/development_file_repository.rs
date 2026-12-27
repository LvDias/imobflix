use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::DevelopmentFile;

pub const MAX_DEVELOPMENT_FILES: i64 = 50;

#[async_trait]
pub trait DevelopmentFileRepository: Send + Sync {
    /// Newest first. `NotFound` when the development is not here or was removed.
    async fn list(
        &self,
        workspace_id: Uuid,
        development_id: Uuid,
    ) -> Result<Vec<DevelopmentFile>, UseCaseError>;
    async fn check_room(&self, file: &DevelopmentFile) -> Result<(), UseCaseError>;
    async fn register(
        &self,
        file: &DevelopmentFile,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
    async fn remove(&self, file: &DevelopmentFile, audit: OutboxEvent) -> Result<(), UseCaseError>;
    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
