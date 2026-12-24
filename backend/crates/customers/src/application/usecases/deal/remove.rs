use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::deal_event;
use crate::application::repositories::traits::{DealRepository, StageRepository};
use crate::enterprise::entities::Deal;
use crate::enterprise::value_objects::StageKind;

pub struct RemoveDealRequest {
    pub id: Uuid,
}

pub struct RemoveDealResponse {
    pub data: Deal,
}

pub struct RemoveDealUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
}

impl RemoveDealUseCase {
    pub fn new(
        stage_repository: Arc<dyn StageRepository>,
        deal_repository: Arc<dyn DealRepository>,
    ) -> Self {
        Self {
            stage_repository,
            deal_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveDealRequest,
    ) -> Result<RemoveDealResponse, UseCaseError> {
        actor.require("customer:write")?;

        let workspace_id = actor.workspace_id();
        let deal = self
            .deal_repository
            .find_by_id(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        let stages = self.stage_repository.list(workspace_id).await?;
        let is_closed = stages
            .iter()
            .any(|stage| stage.id() == deal.data().stage_id && stage.kind() == StageKind::Closed);
        if is_closed {
            return Err(UseCaseError::Refused(
                "Para remover, reabra o negócio antes.".into(),
            ));
        }
        let event = deal_event(actor, AuditAction::Deleted, Some(&deal), &deal)?;
        self.deal_repository
            .remove(actor.into(), &deal, &event)
            .await?;

        Ok(RemoveDealResponse { data: deal })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryDealRepository, InMemoryStageRepository,
    };
    use crate::test_support::{actor, buyer, deal_with};

    #[tokio::test]
    async fn any_deal_can_be_removed_except_a_closed_one() {
        let workspace_id = Uuid::now_v7();
        let stages = Arc::new(InMemoryStageRepository::default());
        let list = stages.list(workspace_id).await.unwrap();
        let [open, closed, lost] = [1, 5, 6].map(|index: usize| {
            deal_with(workspace_id, list[index].id(), vec![buyer(Uuid::now_v7())])
        });
        let deals = Arc::new(
            InMemoryDealRepository::default()
                .with(open.clone())
                .with(closed.clone())
                .with(lost.clone()),
        );
        let use_case = RemoveDealUseCase::new(stages, deals.clone());
        let remove = async |actor: &Actor, deal: &Deal| {
            let request = RemoveDealRequest { id: deal.id() };
            use_case.handle(actor, request).await
        };

        let reader = actor(workspace_id, &["customer:read"]);
        assert!(matches!(
            remove(&reader, &open).await,
            Err(UseCaseError::Forbidden)
        ));
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert!(matches!(
            remove(&stranger, &open).await,
            Err(UseCaseError::NotFound("deal"))
        ));
        let writer = actor(workspace_id, &["customer:write"]);
        assert!(remove(&writer, &open).await.is_ok());
        assert!(remove(&writer, &lost).await.is_ok());
        assert!(matches!(
            remove(&writer, &closed).await,
            Err(UseCaseError::Refused(_))
        ));
        assert!(deals.deals() == [closed.clone()]);
        assert_eq!(deals.events().len(), 2);
        assert_eq!(deals.events()[0].payload["action"], "deleted");
    }
}
