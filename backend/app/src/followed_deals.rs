use async_trait::async_trait;
use customers::SimpleStage;
use properties::{FollowedDeal, FollowedDeals, FollowedStage};
use shared_kernel::{Actor, PageRequest, UseCaseError, clock};
use sqlx::PgPool;
use uuid::Uuid;

pub struct DealsOfCustomers(pub PgPool);

fn followed_stage(stage: SimpleStage) -> FollowedStage {
    match stage {
        SimpleStage::Received => FollowedStage::Received,
        SimpleStage::InContact => FollowedStage::InContact,
        SimpleStage::Visit => FollowedStage::Visit,
        SimpleStage::Proposal => FollowedStage::Proposal,
        SimpleStage::Documentation => FollowedStage::Documentation,
        SimpleStage::Closed => FollowedStage::Closed,
        SimpleStage::NotAdvanced => FollowedStage::NotAdvanced,
    }
}

#[async_trait]
impl FollowedDeals for DealsOfCustomers {
    async fn list(
        &self,
        actor: &Actor,
        property_ids: &[Uuid],
        page: PageRequest,
    ) -> Result<(Vec<FollowedDeal>, u64), UseCaseError> {
        let (deals, total) =
            customers::followed_deals(&self.0, actor, property_ids, page, clock::now()).await?;
        let deals = deals.into_iter().map(|deal| FollowedDeal {
            property_id: deal.property_id,
            stage: followed_stage(deal.stage),
            since: deal.since,
            customer_name: deal.buyer,
        });
        Ok((deals.collect(), total))
    }
}
