use shared_kernel::{Actor, UseCaseError};
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use super::postgres_deal_query::IS_OPEN;
use super::scope::sees_deal;
use crate::application::scope::Scope;

/// The deal is open, has this unit and is seen by the actor, and stays so until the transaction ends.
pub async fn hold_reserved_deal(
    conn: &mut PgConnection,
    actor: &Actor,
    deal_id: Uuid,
    unit_id: Uuid,
) -> Result<bool, UseCaseError> {
    let scope = Scope::from(actor);
    let sees = sees_deal("d", 4);
    let sql = format!(
        "SELECT 1 FROM customers.deals d WHERE d.workspace_id = $1 AND d.id = $2 AND d.unit_id = $3 \
         AND d.deleted_at IS NULL AND {IS_OPEN} AND {sees} FOR SHARE OF d"
    );
    let held = sqlx::query(AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(deal_id)
        .bind(unit_id)
        .bind(scope.only_user())
        .fetch_optional(conn)
        .await?;
    Ok(held.is_some())
}

/// Of the pairs of deal and unit, each deal that was neither removed nor transferred: whether it is open, and
/// whether it was won, both with that unit. Nothing else is told of it.
pub async fn standing_of_reserved_deals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    reserved: &[(Uuid, Uuid)],
) -> Result<Vec<(Uuid, bool, bool)>, UseCaseError> {
    let (deals, units): (Vec<Uuid>, Vec<Uuid>) = reserved.iter().copied().unzip();
    let sql = format!(
        "SELECT d.id, w.has_unit AND {IS_OPEN}, w.has_unit AND d.closed_on IS NOT NULL \
         FROM customers.deals d JOIN unnest($2::uuid[], $3::uuid[]) r (deal_id, unit_id) ON r.deal_id = d.id \
         CROSS JOIN LATERAL (SELECT d.unit_id IS NOT DISTINCT FROM r.unit_id AS has_unit) w \
         WHERE d.workspace_id = $1 AND d.deleted_at IS NULL AND d.transferred_at IS NULL"
    );
    Ok(sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(deals)
        .bind(units)
        .fetch_all(conn)
        .await?)
}

pub async fn has_open_deal(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    unit_id: Uuid,
) -> Result<bool, UseCaseError> {
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM customers.deals d WHERE d.workspace_id = $1 AND d.unit_id = $2 \
         AND d.deleted_at IS NULL AND d.transferred_at IS NULL AND {IS_OPEN})"
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(unit_id)
        .fetch_one(conn)
        .await?)
}

/// The ones that the actor may open.
pub async fn seen_deals(
    conn: &mut PgConnection,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, UseCaseError> {
    if actor.require("customer:read").is_err() {
        return Ok(Vec::new());
    }
    let scope = Scope::from(actor);
    let sees = sees_deal("d", 3);
    let sql = format!(
        "SELECT d.id FROM customers.deals d \
         WHERE d.workspace_id = $1 AND d.id = ANY ($2) AND d.deleted_at IS NULL AND {sees}"
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(ids)
        .bind(scope.only_user())
        .fetch_all(conn)
        .await?)
}
