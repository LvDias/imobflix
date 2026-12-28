use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Duration;

use super::property_link::linked_floor_plans;
use super::{CardView, DealSearch};
use crate::application::ports::{MemberDirectory, PropertyDirectory};
use crate::application::queries::{DealFilter, DealQuery};
use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::{Funnel, Stage};
use crate::enterprise::value_objects::FunnelKind;

pub const CARDS_PER_STAGE: u32 = 30;

pub struct GetBoardRequest {
    pub search: DealSearch,
}

pub struct BoardColumn {
    pub stage: Stage,
    pub total: u64,
    pub cards: Vec<CardView>,
}

pub struct GetBoardResponse {
    pub data: Vec<BoardColumn>,
}

pub struct GetBoardUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_query: Arc<dyn DealQuery>,
    members: Arc<dyn MemberDirectory>,
    properties: Arc<dyn PropertyDirectory>,
    stopped_after: Duration,
}

impl GetBoardUseCase {
    pub fn new(
        stage_repository: Arc<dyn StageRepository>,
        deal_query: Arc<dyn DealQuery>,
        members: Arc<dyn MemberDirectory>,
        properties: Arc<dyn PropertyDirectory>,
        stopped_after: Duration,
    ) -> Self {
        Self {
            stage_repository,
            deal_query,
            members,
            properties,
            stopped_after,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetBoardRequest,
    ) -> Result<GetBoardResponse, UseCaseError> {
        actor.require("customer:read")?;

        let workspace_id = actor.workspace_id();
        let members = self.members.list(workspace_id).await?;
        let kind = request.search.funnel.unwrap_or(FunnelKind::Sale);
        let filter = DealFilter {
            funnel: Some(kind),
            ..request.search.into_filter(actor, &members)?
        };
        let stages = self.stage_repository.list(workspace_id).await?;
        let funnel = Funnel::restore(workspace_id, kind, stages);
        funnel.require_stages()?;
        let mut pages = self
            .deal_query
            .board(actor.into(), &filter, i64::from(CARDS_PER_STAGE))
            .await?;
        let cards = pages.iter().flat_map(|page| &page.cards);
        let ids = cards.filter_map(|card| card.floor_plan_id).collect();
        let floor_plans = linked_floor_plans(self.properties.as_ref(), actor, ids).await?;
        let now = clock::now();
        let data = funnel
            .stages()
            .iter()
            .cloned()
            .map(|stage| {
                let page = pages
                    .iter()
                    .position(|page| page.stage_id == stage.id())
                    .map(|index| pages.swap_remove(index));
                let (total, cards) = page.map_or((0, Vec::new()), |page| (page.total, page.cards));
                BoardColumn {
                    stage,
                    total,
                    cards: cards
                        .into_iter()
                        .map(|card| {
                            CardView::new(card, &members, now, self.stopped_after, &floor_plans)
                        })
                        .collect(),
                }
            })
            .collect();

        Ok(GetBoardResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
    use crate::application::queries::DealCard;
    use crate::application::queries::fakes::{InMemoryDealQuery, card};
    use crate::application::repositories::fakes::InMemoryStageRepository;
    use crate::enterprise::value_objects::StageKind;
    use crate::test_support::{actor, member};

    #[tokio::test]
    async fn every_stage_has_a_column_and_cards_show_only_current_members() {
        let workspace_id = Uuid::now_v7();
        let stages = Arc::new(InMemoryStageRepository::default());
        let visit = stages.list(workspace_id).await.unwrap()[2].id();
        let here = member("Ana Inventada", true);
        let left = member("Bia Inventada", false);
        let stopped = DealCard {
            stage_id: visit,
            assignees: vec![left.user_id, here.user_id],
            ..card(StageKind::Open, clock::now() - Duration::days(9))
        };
        let use_case = GetBoardUseCase::new(
            stages,
            Arc::new(InMemoryDealQuery::default().with_card(workspace_id, stopped)),
            Arc::new(
                InMemoryMemberDirectory::default()
                    .with(workspace_id, here.clone())
                    .with(workspace_id, left),
            ),
            Arc::new(InMemoryPropertyDirectory::default()),
            Duration::days(7),
        );
        let request = || GetBoardRequest {
            search: DealSearch::default(),
        };

        let reader = actor(workspace_id, &["customer:read"]);
        let columns = use_case.handle(&reader, request()).await.unwrap().data;
        assert_eq!(columns.len(), 7);
        let totals: Vec<u64> = columns.iter().map(|column| column.total).collect();
        assert_eq!(totals, [0, 0, 1, 0, 0, 0, 0]);
        let card = &columns[2].cards[0];
        assert_eq!(card.assignees, [here]);
        assert_eq!(card.stopped_days, Some(9));
        assert!(!card.is_late);

        let rent = GetBoardRequest {
            search: DealSearch {
                funnel: Some(FunnelKind::Rent),
                ..DealSearch::default()
            },
        };
        let refused = use_case.handle(&reader, rent).await.err().unwrap();
        assert_eq!(refused.body().error.field.as_deref(), Some("funnel"));

        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case.handle(&finance, request()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
