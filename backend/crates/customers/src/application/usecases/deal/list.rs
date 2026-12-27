use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

use super::property_link::{linked_floor_plans, require_developments};
use super::{CardView, DealSearch};
use crate::application::ports::{MemberDirectory, PropertyDirectory};
use crate::application::queries::{DealFilter, DealQuery, DealSort, DealTotals};

pub struct ListDealsRequest {
    pub search: DealSearch,
    pub contact_id: Option<Uuid>,
    pub property_id: Option<Uuid>,
    pub development_id: Option<Uuid>,
    pub stage_id: Option<Uuid>,
    pub stopped: bool,
    /// Who wrote through a form and has no answer. After the days of a stopped deal, it is one of those.
    pub new_leads: bool,
    pub sort: DealSort,
    pub page: PageRequest,
}

pub struct ListDealsResponse {
    pub data: Vec<CardView>,
    pub meta: PageMeta,
    pub totals: DealTotals,
}

pub struct ListDealsUseCase {
    deal_query: Arc<dyn DealQuery>,
    members: Arc<dyn MemberDirectory>,
    properties: Arc<dyn PropertyDirectory>,
    stopped_after: Duration,
}

impl ListDealsUseCase {
    pub fn new(
        deal_query: Arc<dyn DealQuery>,
        members: Arc<dyn MemberDirectory>,
        properties: Arc<dyn PropertyDirectory>,
        stopped_after: Duration,
    ) -> Self {
        Self {
            deal_query,
            members,
            properties,
            stopped_after,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDealsRequest,
    ) -> Result<ListDealsResponse, UseCaseError> {
        actor.require("customer:read")?;
        let properties = self.properties.as_ref();
        if request.development_id.is_some() {
            require_developments(properties, actor, "development_id")?;
        }

        let now = clock::now();
        let members = self.members.list(actor.workspace_id()).await?;
        let filter = DealFilter {
            contact_id: request.contact_id,
            property_id: request.property_id,
            development_id: request.development_id,
            stage_id: request.stage_id,
            stopped_since: request.stopped.then(|| now - self.stopped_after),
            new_since: request.new_leads.then(|| now - self.stopped_after),
            ..request.search.into_filter(actor, &members)?
        };
        let (cards, totals) = self
            .deal_query
            .list(actor.into(), &filter, request.sort, request.page)
            .await?;
        let ids = cards.iter().filter_map(|card| card.floor_plan_id).collect();
        let floor_plans = linked_floor_plans(properties, actor, ids).await?;

        Ok(ListDealsResponse {
            data: cards
                .into_iter()
                .map(|card| CardView::new(card, &members, now, self.stopped_after, &floor_plans))
                .collect(),
            meta: request.page.meta(totals.total),
            totals,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
    use crate::application::queries::fakes::{InMemoryDealQuery, card};
    use crate::enterprise::value_objects::StageKind;
    use crate::test_support::actor;

    #[tokio::test]
    async fn the_list_passes_its_filters_and_never_shows_another_workspace() {
        let workspace_id = Uuid::now_v7();
        let query = Arc::new(
            InMemoryDealQuery::default()
                .with_card(workspace_id, card(StageKind::New, clock::now()))
                .with_card(Uuid::now_v7(), card(StageKind::New, clock::now())),
        );
        let use_case = ListDealsUseCase::new(
            query.clone(),
            Arc::new(InMemoryMemberDirectory::default()),
            Arc::new(InMemoryPropertyDirectory::default()),
            Duration::days(7),
        );
        let [contact_id, property_id] = [Uuid::now_v7(); 2].map(Some);
        let request = |customer: &str| ListDealsRequest {
            search: DealSearch {
                customer: Some(customer.into()),
                property: Some("   ".into()),
                ..DealSearch::default()
            },
            contact_id,
            property_id,
            development_id: None,
            stage_id: None,
            stopped: true,
            new_leads: true,
            sort: DealSort::LongestStopped,
            page: PageRequest::default(),
        };

        let reader = actor(workspace_id, &["customer:read"]);
        let response = use_case.handle(&reader, request(" Ana ")).await.unwrap();
        assert_eq!(response.data.len(), 1);
        assert_eq!(response.meta.total, 1);
        let filter = query.last_filter();
        assert_eq!(filter.customer.as_deref(), Some("Ana"));
        assert_eq!(filter.property, None);
        assert_eq!(filter.contact_id, contact_id);
        assert_eq!(filter.property_id, property_id);
        let since = filter.stopped_since.unwrap();
        assert!(clock::now() - since >= Duration::days(7));
        assert_eq!(filter.new_since, Some(since));

        let invalid = use_case.handle(&reader, request("a\0b")).await;
        assert_eq!(invalid.err().unwrap().status().as_u16(), 422);
        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case.handle(&finance, request("Ana")).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
