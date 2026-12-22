use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

use super::CardView;
use crate::application::ports::MemberDirectory;
use crate::application::queries::{DealDetail, DealQuery};

pub struct GetDealRequest {
    pub id: Uuid,
}

pub struct DealView {
    pub detail: DealDetail,
    pub card: CardView,
}

pub struct GetDealResponse {
    pub data: DealView,
}

pub struct GetDealUseCase {
    deal_query: Arc<dyn DealQuery>,
    members: Arc<dyn MemberDirectory>,
    stopped_after: Duration,
}

impl GetDealUseCase {
    pub fn new(
        deal_query: Arc<dyn DealQuery>,
        members: Arc<dyn MemberDirectory>,
        stopped_after: Duration,
    ) -> Self {
        Self {
            deal_query,
            members,
            stopped_after,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDealRequest,
    ) -> Result<GetDealResponse, UseCaseError> {
        actor.require("customer:read")?;

        let detail = self
            .deal_query
            .detail(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        let members = self.members.list(actor.workspace_id()).await?;
        let card = CardView::new(
            detail.card.clone(),
            &members,
            clock::now(),
            self.stopped_after,
        );

        Ok(GetDealResponse {
            data: DealView { detail, card },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::queries::fakes::{InMemoryDealQuery, card};
    use crate::enterprise::entities::Deal;
    use crate::enterprise::value_objects::StageKind;
    use crate::test_support::{actor, buyer, deal_with};

    #[tokio::test]
    async fn a_deal_opens_only_in_its_workspace_and_with_customer_read() {
        let deal: Deal = deal_with(Uuid::now_v7(), Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
        let id = deal.id();
        let workspace_id = deal.workspace_id();
        let detail = DealDetail {
            card: card(StageKind::New, clock::now()),
            parties: Vec::new(),
            leads: Vec::new(),
            created_at: clock::now(),
            deal,
        };
        let use_case = GetDealUseCase::new(
            Arc::new(InMemoryDealQuery::default().with_detail(detail)),
            Arc::new(InMemoryMemberDirectory::default()),
            Duration::days(7),
        );

        let reader = actor(workspace_id, &["customer:read"]);
        let found = use_case.handle(&reader, GetDealRequest { id }).await;
        assert_eq!(found.unwrap().data.detail.deal.id(), id);

        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        let refused = use_case.handle(&stranger, GetDealRequest { id }).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("deal"))));
        let finance = actor(workspace_id, &["finance:access"]);
        let refused = use_case.handle(&finance, GetDealRequest { id }).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
