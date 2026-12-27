use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::StoredFile;

#[async_trait]
pub trait CleanupRepository: Send + Sync {
    async fn delete_rate_limits(&self, last_hit_before: OffsetDateTime)
    -> Result<(), UseCaseError>;

    async fn delete_sessions(&self, over_before: OffsetDateTime) -> Result<(), UseCaseError>;

    async fn delete_recovery_links(&self, expired_at: OffsetDateTime) -> Result<(), UseCaseError>;

    async fn delete_contact_changes(
        &self,
        created_before: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn delete_previous_emails(
        &self,
        replaced_before: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn delete_person_events(
        &self,
        occurred_before: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError>;

    async fn profile_files_in_use(&self) -> Result<HashSet<StoredFile>, UseCaseError>;
}
