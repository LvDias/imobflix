use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

/// What linking a deal to a unit asks of it.
#[derive(sqlx::FromRow)]
pub struct LinkedUnit {
    pub floor_plan_id: Uuid,
    /// Its own.
    pub price_cents: Option<i64>,
}

/// A unit that deals are linked to or reserved, with only their reservations.
pub struct DealUnit {
    pub id: Uuid,
    pub block: Option<String>,
    pub number: String,
    pub development_name: String,
    pub reservations: Vec<DealReservation>,
}

#[derive(sqlx::FromRow)]
pub struct DealReservation {
    pub id: Uuid,
    unit_id: Uuid,
    pub deal_id: Uuid,
    pub created_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
    pub closed_at: Option<OffsetDateTime>,
    pub closed_as: Option<String>,
}

/// The ids that lost their deals.
#[derive(Default)]
pub struct LeftUnits {
    pub unit_ids: Vec<Uuid>,
    pub reservation_ids: Vec<Uuid>,
}

const OF_DEALS: &str = "u.workspace_id = $1 AND (u.id = ANY ($3) OR u.id IN (SELECT r.unit_id \
     FROM properties.unit_reservations r WHERE r.workspace_id = $1 AND r.deal_id = ANY ($2)))";

/// None when it was removed, or its development was. No lock: a unit in a deal may be removed at any time.
pub async fn linked_unit(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    development_id: Uuid,
    id: Uuid,
) -> Result<Option<LinkedUnit>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT u.floor_plan_id, u.price_cents FROM properties.units u \
         JOIN properties.developments d ON d.workspace_id = u.workspace_id AND d.id = u.development_id \
         WHERE u.workspace_id = $1 AND u.development_id = $2 AND u.id = $3 \
         AND u.deleted_at IS NULL AND d.deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(development_id)
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Removed units and closed reservations too. `unit_ids` are the ones that the deals are linked to.
pub async fn units_of_deals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_ids: &[Uuid],
    unit_ids: &[Uuid],
) -> Result<Vec<DealUnit>, UseCaseError> {
    let units: Vec<(Uuid, Option<String>, String, String)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT u.id, u.block, u.number, d.name FROM properties.units u \
             JOIN properties.developments d ON d.workspace_id = u.workspace_id AND d.id = u.development_id \
             WHERE {OF_DEALS} ORDER BY d.name, u.block_key, char_length(u.number_key), u.number_key, u.id"
        )))
        .bind(workspace_id)
        .bind(deal_ids)
        .bind(unit_ids)
        .fetch_all(&mut *conn)
        .await?;
    if units.is_empty() {
        return Ok(Vec::new());
    }
    // "replaced" would tell this customer that another one wanted the unit.
    let mut reservations: Vec<DealReservation> = sqlx::query_as(
        "SELECT id, unit_id, deal_id, created_at, ends_at, closed_at, \
         CASE closed_as WHEN 'replaced' THEN 'released' ELSE closed_as END AS closed_as \
         FROM properties.unit_reservations WHERE workspace_id = $1 AND deal_id = ANY ($2) \
         ORDER BY created_at, id",
    )
    .bind(workspace_id)
    .bind(deal_ids)
    .fetch_all(conn)
    .await?;
    let units = units
        .into_iter()
        .map(|(id, block, number, development_name)| {
            let (own, others) = std::mem::take(&mut reservations)
                .into_iter()
                .partition(|one| one.unit_id == id);
            reservations = others;
            DealUnit {
                id,
                block,
                number,
                development_name,
                reservations: own,
            }
        });
    Ok(units.collect())
}

/// The caller holds the deals, so no reservation of theirs appears meanwhile. One still open stays open, without
/// a deal, and asks for an answer. The units, their situation and their dates stay.
pub async fn leave_units(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_ids: &[Uuid],
    unit_ids: &[Uuid],
) -> Result<LeftUnits, UseCaseError> {
    let unit_ids: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT u.id FROM properties.units u WHERE {OF_DEALS} ORDER BY u.id FOR UPDATE"
    )))
    .bind(workspace_id)
    .bind(deal_ids)
    .bind(unit_ids)
    .fetch_all(&mut *conn)
    .await?;
    if unit_ids.is_empty() {
        return Ok(LeftUnits::default());
    }
    let reservation_ids = sqlx::query_scalar(
        "UPDATE properties.unit_reservations SET deal_id = NULL \
         WHERE workspace_id = $1 AND deal_id = ANY ($2) RETURNING id",
    )
    .bind(workspace_id)
    .bind(deal_ids)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE properties.units SET version = version + 1 WHERE workspace_id = $1 AND id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(&unit_ids)
    .execute(conn)
    .await?;
    Ok(LeftUnits {
        unit_ids,
        reservation_ids,
    })
}
