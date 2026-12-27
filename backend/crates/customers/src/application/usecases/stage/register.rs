use std::sync::Arc;

use crate::application::audit::stage_event;
use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::{Funnel, Stage};
use crate::enterprise::value_objects::FunnelKind;
use shared_kernel::{Actor, AuditAction, UseCaseError};

pub struct RegisterStageRequest {
    pub funnel: FunnelKind,
    pub name: String,
}

pub struct RegisterStageResponse {
    pub data: Stage,
}

pub struct RegisterStageUseCase {
    stage_repository: Arc<dyn StageRepository>,
}

impl RegisterStageUseCase {
    pub fn new(stage_repository: Arc<dyn StageRepository>) -> Self {
        Self { stage_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterStageRequest,
    ) -> Result<RegisterStageResponse, UseCaseError> {
        actor.require("workspace:write")?;

        let workspace_id = actor.workspace_id();
        let stages = self.stage_repository.list(workspace_id).await?;
        let before = Funnel::restore(workspace_id, request.funnel, stages);
        before.require_stages()?;
        let (after, stage) = before.added(request.name)?;
        let event = stage_event(actor, AuditAction::Created, None, &stage)?;
        self.stage_repository
            .save(actor.into(), &before, &after, &[event])
            .await?;

        Ok(RegisterStageResponse { data: stage })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryStageRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn a_stage_enters_before_the_end_with_audit_and_only_for_who_manages_the_workspace() {
        let repository = Arc::new(InMemoryStageRepository::default());
        let use_case = RegisterStageUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let request = || RegisterStageRequest {
            funnel: FunnelKind::Sale,
            name: "Vistoria".into(),
        };

        let broker = actor(workspace_id, &["customer:read", "customer:write"]);
        let refused = use_case.handle(&broker, request()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));

        let owner = actor(workspace_id, &["workspace:write"]);
        let stage = use_case.handle(&owner, request()).await.unwrap().data;
        let stages = repository.list(workspace_id).await.unwrap();
        assert_eq!(stages[5], stage);
        let events = repository.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload["entity"], "stage");
        assert_eq!(events[0].payload["action"], "created");
        assert_eq!(events[0].payload["changes"]["name"], json!("Vistoria"));
    }

    #[tokio::test]
    async fn a_stage_of_rentals_leaves_the_ones_of_sales_as_they_are() {
        let owner = actor(Uuid::now_v7(), &["workspace:write"]);
        let request = || RegisterStageRequest {
            funnel: FunnelKind::Rent,
            name: "Vistoria".into(),
        };
        let repository = Arc::new(InMemoryStageRepository::with_rent());
        let before = repository.list(owner.workspace_id()).await.unwrap();
        let use_case = RegisterStageUseCase::new(repository.clone());
        let stage = use_case.handle(&owner, request()).await.unwrap().data;
        let after = repository.list(owner.workspace_id()).await.unwrap();
        assert_eq!(after[..7], before[..7]);
        assert_eq!(after[13], stage);
        assert_eq!(
            repository.events()[0].payload["changes"]["funnel"],
            json!("rent")
        );

        let without = RegisterStageUseCase::new(Arc::new(InMemoryStageRepository::default()));
        let refused = without.handle(&owner, request()).await.err().unwrap();
        assert_eq!(refused.body().error.field.as_deref(), Some("funnel"));
    }
}
