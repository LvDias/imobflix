use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::StageRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Funnel, Stage};
use crate::enterprise::value_objects::FunnelKind;

#[derive(Default)]
pub struct InMemoryStageRepository {
    stages: Mutex<HashMap<Uuid, Vec<Stage>>>,
    events: Mutex<Vec<OutboxEvent>>,
    has_rent: bool,
}

impl InMemoryStageRepository {
    pub fn with_rent() -> Self {
        Self {
            has_rent: true,
            ..Self::default()
        }
    }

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
            .or_insert_with(|| {
                FunnelKind::ALL
                    .iter()
                    .filter(|kind| **kind == FunnelKind::Sale || self.has_rent)
                    .flat_map(|kind| Stage::first_of(workspace_id, *kind))
                    .collect()
            })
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
        let workspace_id = before.workspace_id();
        let stored = stages.entry(workspace_id).or_default();
        if Funnel::restore(workspace_id, before.kind(), stored.clone()) != *before {
            return Err(UseCaseError::Conflict("stage".into()));
        }
        stored.retain(|stage| stage.funnel() != before.kind());
        stored.extend_from_slice(after.stages());
        stored.sort_by_key(|stage| stage.funnel() == FunnelKind::Rent);
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }
}
