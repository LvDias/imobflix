use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::stage_event;
use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::{Funnel, Stage};

pub struct ReorderStagesRequest {
    pub stage_ids: Vec<Uuid>,
}

pub struct ReorderStagesResponse {
    pub data: Vec<Stage>,
}

pub struct ReorderStagesUseCase {
    stage_repository: Arc<dyn StageRepository>,
}

impl ReorderStagesUseCase {
    pub fn new(stage_repository: Arc<dyn StageRepository>) -> Self {
        Self { stage_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReorderStagesRequest,
    ) -> Result<ReorderStagesResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let workspace_id = actor.workspace_id();
        let stages = self.stage_repository.list(workspace_id).await?;
        let before = Funnel::with(workspace_id, request.stage_ids.first().copied(), stages);
        let after = before.reordered(&request.stage_ids)?;
        let events = after
            .stages()
            .iter()
            .filter(|stage| before.find(stage.id()) != Some(stage))
            .map(|stage| stage_event(actor, AuditAction::Updated, before.find(stage.id()), stage))
            .collect::<Result<Vec<_>, _>>()?;
        if after != before {
            self.stage_repository
                .save(actor.into(), &before, &after, &events)
                .await?;
        }

        Ok(ReorderStagesResponse {
            data: after.stages().to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryStageRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn a_new_order_is_saved_with_one_audit_record_per_stage_that_moved() {
        let repository = Arc::new(InMemoryStageRepository::default());
        let use_case = ReorderStagesUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let stages = repository.list(workspace_id).await.unwrap();
        let order = [2, 1, 3, 4].map(|index: usize| stages[index].id());
        let request = || ReorderStagesRequest {
            stage_ids: order.to_vec(),
        };

        let broker = actor(workspace_id, &["customer:read", "customer:write"]);
        let refused = use_case.handle(&broker, request()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));

        let owner = actor(workspace_id, &["workspace:write"]);
        for _ in 0..2 {
            let data = use_case.handle(&owner, request()).await.unwrap().data;
            assert_eq!(data, repository.list(workspace_id).await.unwrap());
            assert_eq!(data[1].name(), "Visita");
        }
        let events = repository.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].payload["entity_id"], json!(order[0]));
        assert_eq!(events[0].payload["changes"], json!({ "position": 1 }));
    }
}
