use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::entities::DealStanding;

/// What only `customers` knows of the deals that reserve units, by id and without a name (ADR 0004).
#[async_trait]
pub trait ReservedDeals: Send + Sync {
    /// Until the transaction ends, the deal stays open and with this unit. False when it is not, or when the
    /// actor does not see it. Asked before the development and the unit are locked.
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        deal_id: Uuid,
        unit_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// Of the pairs of deal and unit, without the deals that are gone. Only reads: nothing waits.
    async fn standing(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        reserved: &[(Uuid, Uuid)],
    ) -> Result<Vec<(Uuid, DealStanding)>, UseCaseError>;

    /// An open deal has this unit, with or without a reservation. Only reads.
    async fn has_open(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        unit_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    async fn seen(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        deal_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;
}
