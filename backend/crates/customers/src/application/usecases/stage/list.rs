use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::Stage;

pub struct ListStagesRequest;

pub struct ListStagesResponse {
    pub data: Vec<Stage>,
}

pub struct ListStagesUseCase {
    stage_repository: Arc<dyn StageRepository>,
}

impl ListStagesUseCase {
    pub fn new(stage_repository: Arc<dyn StageRepository>) -> Self {
        Self { stage_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListStagesRequest,
    ) -> Result<ListStagesResponse, UseCaseError> {
        actor.require("customer:read")?;

        let data = self.stage_repository.list(actor.workspace_id()).await?;

        Ok(ListStagesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryStageRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn the_funnel_starts_with_seven_stages_and_needs_customer_read() {
        let use_case = ListStagesUseCase::new(Arc::new(InMemoryStageRepository::default()));
        let workspace_id = Uuid::now_v7();

        let reader = actor(workspace_id, &["customer:read"]);
        let stages = use_case
            .handle(&reader, ListStagesRequest)
            .await
            .unwrap()
            .data;
        let names: Vec<&str> = stages.iter().map(Stage::name).collect();
        assert_eq!(
            names,
            [
                "Novo",
                "Em contato",
                "Visita",
                "Proposta",
                "Documentação",
                "Fechado",
                "Perdido"
            ]
        );

        let finance = actor(workspace_id, &["member:read", "finance:access"]);
        assert!(matches!(
            use_case.handle(&finance, ListStagesRequest).await,
            Err(UseCaseError::Forbidden)
        ));
    }
}
