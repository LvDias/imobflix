use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::{PersonEvent, Profile, StepData, StoredFile};
use crate::enterprise::value_objects::ProfileFile;

#[async_trait]
pub trait ProfileRepository: Send + Sync {
    async fn find_by_user_id(&self, user_id: Uuid) -> Result<Option<Profile>, UseCaseError>;

    async fn save_step(
        &self,
        user_id: Uuid,
        data: &StepData,
        expected_version: i32,
        event: Option<&PersonEvent>,
    ) -> Result<(), UseCaseError>;

    async fn replace_file(
        &self,
        user_id: Uuid,
        file: ProfileFile,
        stored: Option<StoredFile>,
        event: &PersonEvent,
    ) -> Result<Option<StoredFile>, UseCaseError>;

    async fn record_reveal(&self, event: &PersonEvent) -> Result<(), UseCaseError>;
}
