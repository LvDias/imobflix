use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

use super::property_link::{linked_development, linked_property};
use super::{CardView, active};
use crate::application::ports::{
    MemberDirectory, PropertyDirectory, RegisteredDevelopment, RegisteredProperty,
};
use crate::application::queries::{DealDetail, DealQuery, MissingToClose};
use crate::application::usecases::departure::HoldShown;
use crate::enterprise::value_objects::MissingDealField;

pub struct GetDealRequest {
    pub id: Uuid,
}

pub struct DealView {
    pub detail: DealDetail,
    pub card: CardView,
    pub missing: Option<MissingToClose>,
    pub linked_property: Option<RegisteredProperty>,
    pub is_link_unavailable: bool,
    /// The name of the captor of the linked property who does not see the deal, and follows its stage.
    pub followed_by: Option<String>,
    pub linked_development: Option<RegisteredDevelopment>,
    /// Only with `linked_development`, and while units are turned on.
    pub linked_unit_id: Option<Uuid>,
    pub shows_fee: bool,
    pub shows_contract: bool,
    pub is_in_agency: bool,
    pub hold: Option<HoldShown>,
}

pub struct GetDealResponse {
    pub data: DealView,
}

pub struct GetDealUseCase {
    deal_query: Arc<dyn DealQuery>,
    members: Arc<dyn MemberDirectory>,
    properties: Arc<dyn PropertyDirectory>,
    stopped_after: Duration,
}

impl GetDealUseCase {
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
        request: GetDealRequest,
    ) -> Result<GetDealResponse, UseCaseError> {
        actor.require("customer:read")?;

        let detail = self
            .deal_query
            .detail(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        let members = self.members.list(actor.workspace_id()).await?;
        let card = CardView::new(
            detail.card.clone(),
            &members,
            clock::now(),
            self.stopped_after,
            &[],
        );

        let shows_fee = actor.require("deal:close").is_ok();
        let missing = detail.deal.data().ending.is_none().then(|| {
            let mut missing = detail.missing_to_close(detail.deal.data());
            missing
                .deal
                .retain(|field| shows_fee || *field != MissingDealField::Fee);
            missing
        });

        let (properties, link) = (self.properties.as_ref(), &detail.deal.data().property);
        let linked_property = linked_property(properties, actor, link.id).await?;
        let linked_development = linked_development(properties, actor, link).await?;
        let linked_unit_id = link
            .unit_id
            .filter(|_| linked_development.is_some() && properties.has_units());
        let is_in_agency = actor.agency_member_id().is_some();
        let is_link_unavailable = is_in_agency && link.id.is_some() && linked_property.is_none();

        let captor = linked_property
            .as_ref()
            .and_then(|property| property.captor_member_id);
        let followed_by = active(&members)
            .find(|member| Some(member.id) == captor && !member.sees_all_customers)
            .filter(|captor| !card.assignees.iter().any(|one| one.id == captor.id))
            .map(|captor| captor.name.clone());

        Ok(GetDealResponse {
            data: DealView {
                hold: detail
                    .hold
                    .as_ref()
                    .map(|hold| HoldShown::new(hold.until, hold.user_id, &members)),
                detail,
                card,
                missing,
                is_link_unavailable,
                followed_by,
                linked_property,
                linked_development,
                linked_unit_id,
                shows_fee,
                is_in_agency,
                shows_contract: actor.require("customer:document").is_ok(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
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
            erasure_request_ids: Vec::new(),
            hold: None,
            deal,
        };
        let use_case = GetDealUseCase::new(
            Arc::new(InMemoryDealQuery::default().with_detail(detail)),
            Arc::new(InMemoryMemberDirectory::default()),
            Arc::new(InMemoryPropertyDirectory::default()),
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
