use async_trait::async_trait;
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

    async fn open(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        reserved: &[(Uuid, Uuid)],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        customers::open_reserved_deals(conn, workspace_id, reserved).await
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
