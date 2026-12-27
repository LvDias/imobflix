use async_trait::async_trait;
use properties::DealStanding;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgConnection;
use uuid::Uuid;

pub struct DealsOfUnits;

#[async_trait]
impl properties::ReservedDeals for DealsOfUnits {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        deal_id: Uuid,
        unit_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        customers::hold_reserved_deal(conn, actor, deal_id, unit_id).await
    }

    async fn standing(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        reserved: &[(Uuid, Uuid)],
    ) -> Result<Vec<(Uuid, DealStanding)>, UseCaseError> {
        let deals = customers::standing_of_reserved_deals(conn, workspace_id, reserved).await?;
        let deals = deals.into_iter().map(|(id, is_open, is_won)| {
            let standing = match (is_open, is_won) {
                (true, _) => DealStanding::Open,
                (_, true) => DealStanding::Won,
                _ => DealStanding::Over,
            };
            (id, standing)
        });
        Ok(deals.collect())
    }

    async fn has_open(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        unit_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        customers::has_open_deal(conn, workspace_id, unit_id).await
    }

    async fn seen(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        deal_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        customers::seen_deals(conn, actor, deal_ids).await
    }
}
