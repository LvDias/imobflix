use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Writer;
use crate::enterprise::entities::RentalFile;

pub const MAX_RENTAL_FILES: i64 = 50;

#[async_trait]
pub trait RentalFileRepository: Send + Sync {
    /// Newest first.
    async fn list(
        &self,
        workspace_id: Uuid,
        rental_id: Uuid,
    ) -> Result<Vec<RentalFile>, UseCaseError>;
    /// `Refused` when the property or somebody of the rental lost their data.
    async fn check_room(&self, writer: &Writer<'_>, file: &RentalFile) -> Result<(), UseCaseError>;
    async fn register(
        &self,
        writer: &Writer<'_>,
        file: &RentalFile,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
    async fn remove(
        &self,
        writer: &Writer<'_>,
        file: &RentalFile,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError>;
}
