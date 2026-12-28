use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{BoardPage, DealCard, DealDetail, DealFilter, DealQuery, DealSort, DealTotals};
use crate::application::scope::Scope;
use crate::enterprise::value_objects::{FunnelKind, StageKind};

pub fn card(stage_kind: StageKind, last_movement_at: OffsetDateTime) -> DealCard {
    DealCard {
        id: Uuid::now_v7(),
        version: 1,
        stage_id: Uuid::now_v7(),
        stage_kind,
        funnel: FunnelKind::Sale,
        contact_id: Uuid::now_v7(),
        customer_name: "Ana Inventada".into(),
        property_title: None,
        floor_plan_id: None,
        value_cents: None,
        ending: None,
        due_on: None,
        labels: Vec::new(),
        next_action: None,
        assignees: Vec::new(),
        checklist_done: 0,
        checklist_total: 0,
        possible_duplicate: false,
        held_until: None,
        contact_role: None,
        waiting_name: None,
        waiting_since: None,
        last_movement_at,
        updated_at: last_movement_at,
    }
}

#[derive(Default)]
pub struct InMemoryDealQuery {
    cards: Vec<(Uuid, DealCard)>,
    details: Vec<DealDetail>,
    filters: Mutex<Vec<DealFilter>>,
}

impl InMemoryDealQuery {
    pub fn with_card(mut self, workspace_id: Uuid, card: DealCard) -> Self {
        self.cards.push((workspace_id, card));
        self
    }

    pub fn with_detail(mut self, detail: DealDetail) -> Self {
        self.details.push(detail);
        self
    }

    pub fn last_filter(&self) -> DealFilter {
        self.filters.lock().unwrap().last().cloned().unwrap()
    }

    fn cards_of(&self, workspace_id: Uuid, filter: &DealFilter) -> Vec<DealCard> {
        self.filters.lock().unwrap().push(filter.clone());
        self.cards
            .iter()
            .filter(|(workspace, _)| *workspace == workspace_id)
            .map(|(_, card)| card.clone())
            .collect()
    }
}

#[async_trait]
impl DealQuery for InMemoryDealQuery {
    async fn board(
        &self,
        scope: Scope,
        filter: &DealFilter,
        _cards_per_stage: i64,
    ) -> Result<Vec<BoardPage>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self
            .cards_of(workspace_id, filter)
            .into_iter()
            .map(|card| BoardPage {
                stage_id: card.stage_id,
                total: 1,
                cards: vec![card],
            })
            .collect())
    }

    async fn list(
        &self,
        scope: Scope,
        filter: &DealFilter,
        _sort: DealSort,
        _page: PageRequest,
    ) -> Result<(Vec<DealCard>, DealTotals), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let cards = self.cards_of(workspace_id, filter);
        let total = cards.len() as u64;
        let totals = DealTotals {
            total,
            open: total,
            closed: 0,
        };
        Ok((cards, totals))
    }

    async fn detail(&self, scope: Scope, id: Uuid) -> Result<Option<DealDetail>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        Ok(self
            .details
            .iter()
            .find(|detail| detail.deal.workspace_id() == workspace_id && detail.deal.id() == id)
            .cloned())
    }
}
