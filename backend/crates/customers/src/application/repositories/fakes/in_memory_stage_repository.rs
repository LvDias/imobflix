use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::Stage;

#[derive(Default)]
pub struct InMemoryStageRepository {
    stages: Mutex<HashMap<Uuid, Vec<Stage>>>,
}

#[async_trait]
impl StageRepository for InMemoryStageRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError> {
        Ok(self
            .stages
            .lock()
            .unwrap()
            .entry(workspace_id)
            .or_insert_with(|| Stage::first_of(workspace_id))
            .clone())
    }
}
