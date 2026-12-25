use shared_kernel::UseCaseError;
use sqlx::{AssertSqlSafe, PgConnection};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// The days of the closings that found this person as an owner, with the contact in the given parameter
/// and the account in `$1`. Without the date of a closing that was reopened, the day it was recorded.
pub fn days_of(contact: u8) -> String {
    format!(
        "SELECT CASE WHEN d.closing_id = o.closing_id THEN d.closed_on \
         ELSE (o.recorded_at AT TIME ZONE 'America/Sao_Paulo')::date END AS day \
         FROM customers.closing_owners o JOIN customers.deals d \
         ON d.workspace_id = o.workspace_id AND d.id = o.deal_id \
         WHERE o.workspace_id = $1 AND o.contact_id = ${contact}"
    )
}

pub async fn list(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<Date>, UseCaseError> {
    let days = days_of(2);
    Ok(
        sqlx::query_scalar(AssertSqlSafe(format!("{days} ORDER BY day")))
            .bind(workspace_id)
            .bind(contact_id)
            .fetch_all(conn)
            .await?,
    )
}

/// Who that closing recorded, or the customer they were merged into.
pub async fn of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    closing_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT contact_id FROM customers.closing_owners \
         WHERE workspace_id = $1 AND closing_id = $2 ORDER BY contact_id",
    )
    .bind(workspace_id)
    .bind(closing_id)
    .fetch_all(conn)
    .await?)
}

/// The caller holds the contacts, the deal and the property.
pub async fn record(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    (deal_id, closing_id): (Uuid, Uuid),
    owner_ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.closing_owners \
         (workspace_id, deal_id, closing_id, contact_id, recorded_at) \
         SELECT $1, $2, $3, contact_id, $5 FROM unnest($4::uuid[]) AS contact_id",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .bind(closing_id)
    .bind(owner_ids)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}
