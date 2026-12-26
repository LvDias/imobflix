use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::CleanupRepository;
use crate::enterprise::entities::StoredFile;

#[derive(Default)]
pub struct InMemoryCleanupRepository {
    pub workspace_ids: Vec<Uuid>,
    pub files_in_use: HashSet<StoredFile>,
    pub fails_on_rate_limits: bool,
    pub cutoffs: Mutex<Vec<(&'static str, OffsetDateTime)>>,
}

impl InMemoryCleanupRepository {
    fn record(&self, table: &'static str, cutoff: OffsetDateTime) {
        self.cutoffs.lock().unwrap().push((table, cutoff));
    }
}

#[async_trait]
impl CleanupRepository for InMemoryCleanupRepository {
    async fn delete_rate_limits(
        &self,
        last_hit_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        if self.fails_on_rate_limits {
            return Err(UseCaseError::Internal("invented failure".into()));
        }
        self.record("rate_limits", last_hit_before);
        Ok(())
    }

    async fn delete_sessions(&self, over_before: OffsetDateTime) -> Result<(), UseCaseError> {
        self.record("sessions", over_before);
        Ok(())
    }

    async fn delete_recovery_links(&self, expired_at: OffsetDateTime) -> Result<(), UseCaseError> {
        self.record("recovery_links", expired_at);
        Ok(())
    }

    async fn delete_contact_changes(
        &self,
        created_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        self.record("contact_changes", created_before);
        Ok(())
    }

    async fn delete_previous_emails(
        &self,
        replaced_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        self.record("previous_emails", replaced_before);
        Ok(())
    }

    async fn delete_person_events(
        &self,
        occurred_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        self.record("person_events", occurred_before);
        Ok(())
    }

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self.workspace_ids.clone())
    }

    async fn profile_files_in_use(&self) -> Result<HashSet<StoredFile>, UseCaseError> {
        Ok(self.files_in_use.clone())
    }
}
