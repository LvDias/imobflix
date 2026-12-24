use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::StageRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Funnel, Stage};

#[derive(Default)]
pub struct InMemoryStageRepository {
    stages: Mutex<HashMap<Uuid, Vec<Stage>>>,
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryStageRepository {
    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }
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

    async fn save(
        &self,
        _: Scope,
        before: &Funnel,
        after: &Funnel,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError> {
        let mut stages = self.stages.lock().unwrap();
        if stages.get(&before.workspace_id()).map(Vec::as_slice) != Some(before.stages()) {
            return Err(UseCaseError::Conflict("stage".into()));
        }
        stages.insert(after.workspace_id(), after.stages().to_vec());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }
}
