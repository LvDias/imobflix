use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::deal_event;
use crate::application::repositories::traits::{DealRepository, StageRepository};
use crate::enterprise::entities::{Deal, DealData};
use crate::enterprise::value_objects::{Placement, StageKind};

pub struct PlaceDealRequest {
    pub id: Uuid,
    pub version: i64,
    pub stage_id: Uuid,
    pub placement: Placement,
}

pub struct PlaceDealResponse {
    pub data: Deal,
}

pub struct PlaceDealUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
}

impl PlaceDealUseCase {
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
        request: PlaceDealRequest,
    ) -> Result<PlaceDealResponse, UseCaseError> {
        actor.require("customer:write")?;

        let workspace_id = actor.workspace_id();
        let before = self
            .deal_repository
            .find_by_id(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        if request.placement == Placement::After(before.id()) {
            return Err(UseCaseError::validation(
                "after_deal_id",
                "Escolha outro cartão.",
            ));
        }
        let moves = request.stage_id != before.data().stage_id;
        if moves {
            let stages = self.stage_repository.list(workspace_id).await?;
            let find = |id| stages.iter().find(|stage| stage.id() == id);
            let from = find(before.data().stage_id)
                .ok_or_else(|| UseCaseError::Conflict("deal".into()))?;
            let to = find(request.stage_id).ok_or_else(|| {
                UseCaseError::validation("stage_id", "Esta etapa não existe mais. Escolha outra.")
            })?;
            if from.funnel() != to.funnel() {
                return Err(UseCaseError::validation(
                    "stage_id",
                    "Um negócio não muda de funil. Escolha uma etapa do funil dele.",
                ));
            }
            let (from, to) = (from.kind(), to.kind());
            if to == StageKind::Closed {
                actor.require("deal:close")?;
            }
            accepts(from, to)?;
        }
        let after = before.updated(DealData {
            stage_id: request.stage_id,
            ending: before.data().ending.filter(|_| !moves),
            ..before.data().clone()
        })?;
        let event = moves
            .then(|| deal_event(actor, AuditAction::Updated, Some(&before), &after))
            .transpose()?;
        self.deal_repository
            .place(
                actor.into(),
                &before,
                &after,
                request.placement,
                actor.user_id(),
                event.as_ref(),
            )
            .await?;

        Ok(PlaceDealResponse { data: after })
    }
}

fn accepts(from: StageKind, to: StageKind) -> Result<(), UseCaseError> {
    let refuse = |message: &str| Err(UseCaseError::Refused(message.into()));
    match (from, to) {
        (StageKind::Closed, StageKind::Lost) => {
            refuse("Reabra o negócio antes de marcar como perdido.")
        }
        (StageKind::Closed, _) => refuse("Reabra o negócio antes de mover."),
        (StageKind::Lost, StageKind::Closed) => {
            refuse("Volte o negócio para uma etapa aberta antes de fechar.")
        }
        (_, StageKind::Closed) => refuse("Confirme os dados do fechamento para fechar o negócio."),
        (_, StageKind::Lost) => refuse("Informe o motivo para marcar o negócio como perdido."),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryDealRepository, InMemoryStageRepository,
    };
    use crate::enterprise::entities::Stage;
    use crate::test_support::{actor, buyer, deal_with};

    async fn setup(
        from: usize,
    ) -> (
        Deal,
        Vec<Stage>,
        Arc<InMemoryDealRepository>,
        PlaceDealUseCase,
    ) {
        let workspace_id = Uuid::now_v7();
        let stages = Arc::new(InMemoryStageRepository::default());
        let list = stages.list(workspace_id).await.unwrap();
        let deal = deal_with(workspace_id, list[from].id(), vec![buyer(Uuid::now_v7())]);
        let deals = Arc::new(InMemoryDealRepository::default().with(deal.clone()));
        let use_case = PlaceDealUseCase::new(stages, deals.clone());
        (deal, list, deals, use_case)
    }

    #[tokio::test]
    async fn changing_the_stage_is_audited_and_changing_the_order_is_not() {
        let (deal, stages, deals, use_case) = setup(0).await;
        let writer = actor(deal.workspace_id(), &["customer:write"]);
        let above = Uuid::now_v7();
        for (version, placement) in [(1, Placement::Last), (2, Placement::After(above))] {
            let request = PlaceDealRequest {
                id: deal.id(),
                version,
                stage_id: stages[2].id(),
                placement,
            };
            let moved = use_case.handle(&writer, request).await.unwrap().data;
            assert_eq!(moved.version(), version + 1);
            assert_eq!(moved.data().stage_id, stages[2].id());
        }
        assert_eq!(
            deals.placements(),
            [Placement::Last, Placement::After(above)]
        );
        let events = deals.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].payload["changes"],
            json!({ "stage_id": stages[2].id() })
        );
    }

    #[tokio::test]
    async fn closing_losing_and_reopening_never_happen_by_moving() {
        for (from, allowed) in [
            (0, [true, true, true, true, true, false, false]),
            (4, [true, true, true, true, true, false, false]),
            (5, [false, false, false, false, false, true, false]),
            (6, [true, true, true, true, true, false, true]),
        ] {
            for (to, allowed) in allowed.into_iter().enumerate() {
                let (deal, stages, _, use_case) = setup(from).await;
                let writer = actor(deal.workspace_id(), &["customer:write", "deal:close"]);
                let request = PlaceDealRequest {
                    id: deal.id(),
                    version: 1,
                    stage_id: stages[to].id(),
                    placement: Placement::First,
                };
                let moved = use_case.handle(&writer, request).await;
                match moved {
                    Ok(_) => assert!(allowed, "{from} to {to}"),
                    Err(error) => {
                        assert!(!allowed, "{from} to {to}");
                        assert_eq!(error.body().error.code, "refused");
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn a_deal_moves_only_inside_its_own_funnel() {
        let workspace_id = Uuid::now_v7();
        let writer = actor(workspace_id, &["customer:write"]);
        let stages = Arc::new(InMemoryStageRepository::with_rent());
        let list = stages.list(workspace_id).await.unwrap();
        for (from, to, is_allowed) in [(1, 9, false), (9, 1, false), (9, 12, true)] {
            let deal = deal_with(workspace_id, list[from].id(), vec![buyer(Uuid::now_v7())]);
            let deals = Arc::new(InMemoryDealRepository::default().with(deal.clone()));
            let request = PlaceDealRequest {
                id: deal.id(),
                version: 1,
                stage_id: list[to].id(),
                placement: Placement::First,
            };
            let moved = PlaceDealUseCase::new(stages.clone(), deals)
                .handle(&writer, request)
                .await;
            match moved {
                Ok(_) => assert!(is_allowed, "{from} to {to}"),
                Err(error) => {
                    assert!(!is_allowed, "{from} to {to}");
                    assert_eq!(error.body().error.field.as_deref(), Some("stage_id"));
                }
            }
        }
    }

    #[tokio::test]
    async fn stale_foreign_and_impossible_moves_change_nothing() {
        let (deal, stages, deals, use_case) = setup(0).await;
        let workspace_id = deal.workspace_id();
        let place = async |actor: Actor, version, stage_id, placement| {
            let request = PlaceDealRequest {
                id: deal.id(),
                version,
                stage_id,
                placement,
            };
            let error = use_case.handle(&actor, request).await.err().unwrap();
            error.status().as_u16()
        };
        let writer = || actor(workspace_id, &["customer:write"]);
        let (stage_id, first) = (stages[1].id(), Placement::First);
        assert_eq!(place(writer(), 2, stage_id, first).await, 409);
        assert_eq!(place(writer(), 1, Uuid::now_v7(), first).await, 422);
        let itself = Placement::After(deal.id());
        assert_eq!(place(writer(), 1, stage_id, itself).await, 422);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(place(stranger, 1, stage_id, first).await, 404);
        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(place(reader, 1, stage_id, first).await, 403);
        assert!(deals.deals() == [deal.clone()]);
    }

    #[tokio::test]
    async fn dropping_on_the_closed_stage_without_deal_close_is_403() {
        for from in [0, 6] {
            let (deal, stages, deals, use_case) = setup(from).await;
            let assistant = actor(deal.workspace_id(), &["customer:read", "customer:write"]);
            let request = PlaceDealRequest {
                id: deal.id(),
                version: 1,
                stage_id: stages[5].id(),
                placement: Placement::First,
            };
            let refused = use_case.handle(&assistant, request).await;
            assert!(matches!(refused, Err(UseCaseError::Forbidden)));
            assert!(deals.deals() == [deal]);
        }
    }
}
