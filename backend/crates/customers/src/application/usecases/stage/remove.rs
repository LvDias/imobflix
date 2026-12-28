use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::stage_event;
use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::{Funnel, Stage};

pub struct RemoveStageRequest {
    pub id: Uuid,
}

pub struct RemoveStageResponse {
    pub data: Stage,
}

pub struct RemoveStageUseCase {
    stage_repository: Arc<dyn StageRepository>,
}

impl RemoveStageUseCase {
    pub fn new(stage_repository: Arc<dyn StageRepository>) -> Self {
        Self { stage_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveStageRequest,
    ) -> Result<RemoveStageResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let workspace_id = actor.workspace_id();
        let stages = self.stage_repository.list(workspace_id).await?;
        let before = Funnel::with(workspace_id, Some(request.id), stages);
        let after = before.without(request.id)?;
        let stage = before
            .find(request.id)
            .cloned()
            .ok_or(UseCaseError::NotFound("stage"))?;
        let event = stage_event(actor, AuditAction::Deleted, Some(&stage), &stage)?;
        self.stage_repository
            .save(actor.into(), &before, &after, &[event])
            .await?;

        Ok(RemoveStageResponse { data: stage })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryStageRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn a_removed_stage_leaves_the_funnel_with_audit() {
        let repository = Arc::new(InMemoryStageRepository::default());
        let use_case = RemoveStageUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let id = repository.list(workspace_id).await.unwrap()[2].id();

        let broker = actor(workspace_id, &["customer:read", "customer:write"]);
        let refused = use_case.handle(&broker, RemoveStageRequest { id }).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));

        let owner = actor(workspace_id, &["workspace:write"]);
        let removed = use_case.handle(&owner, RemoveStageRequest { id }).await;
        assert_eq!(removed.unwrap().data.name(), "Visita");
        assert_eq!(repository.list(workspace_id).await.unwrap().len(), 6);
        let events = repository.events();
        assert_eq!(events[0].payload["action"], json!("deleted"));

        let again = use_case.handle(&owner, RemoveStageRequest { id }).await;
        assert!(matches!(again, Err(UseCaseError::NotFound("stage"))));
    }
}
