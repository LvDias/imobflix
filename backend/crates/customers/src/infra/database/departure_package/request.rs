use shared_kernel::{Actor, Channel, UseCaseError, clock, outbox};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::hold_people;
use crate::application::audit::contact_anonymized;
use crate::application::repositories::traits::{Departed, Erased};
use crate::enterprise::value_objects::retention;
use crate::infra::database::erasure::{
    Closings, Reach, erase, erase_package, last_closing, lock_deals,
};

/// In the order of an arrival and of a copy, which wait here. Whether the customer already arrived.
pub async fn hold(conn: &mut PgConnection, departed: Departed) -> Result<bool, UseCaseError> {
    hold_people(conn, departed).await?;
    let has_arrived: Option<bool> = sqlx::query_scalar(
        "SELECT arrived_at IS NOT NULL FROM customers.departure_packages \
         WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3 FOR UPDATE",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_optional(conn)
    .await?;
    Ok(has_arrived.unwrap_or(false))
}

/// The agency loses its own copy, and what waits for the broker stays. Not while a closed deal keeps
/// it, nor before the package was checked, when this is all there is: the routine tries again. The
/// caller called `hold`. Answers the files to delete.
pub async fn erase_copy(
    conn: &mut PgConnection,
    departed: Departed,
    (request_id, recorded_by): (Uuid, Uuid),
    now: OffsetDateTime,
) -> Result<Vec<String>, UseCaseError> {
    let Departed {
        workspace_id,
        departure_id,
        contact_id,
    } = departed;
    let is_checked: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_packages \
         WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3)",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_id)
    .fetch_one(&mut *conn)
    .await?;
    if !is_checked {
        return Ok(Vec::new());
    }
    let is_there: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.contacts \
         WHERE workspace_id = $1 AND id = $2 AND anonymized_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(&mut *conn)
    .await?;
    let storage_keys = if is_there {
        let Some(erased) = erase_original(conn, departed, now).await? else {
            return Ok(Vec::new());
        };
        // In the name of who recorded the request, now or later: the time says nothing of the broker.
        let actor = Actor::new(recorded_by, workspace_id, Vec::new(), Channel::System);
        outbox::publish(conn, &contact_anonymized(&actor, contact_id, &erased)?).await?;
        erased.storage_keys
    } else {
        Vec::new()
    };
    sqlx::query("UPDATE customers.departure_requests SET copy_erased_at = $2 WHERE id = $1")
        .bind(request_id)
        .bind(now)
        .execute(conn)
        .await?;
    Ok(storage_keys)
}

/// None: a closed deal still keeps it.
async fn erase_original(
    conn: &mut PgConnection,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<Option<Erased>, UseCaseError> {
    let Departed {
        workspace_id,
        contact_id,
        ..
    } = departed;
    let deal_ids = lock_deals(conn, workspace_id, contact_id).await?;
    let closed_on =
        last_closing(conn, workspace_id, contact_id, &deal_ids, Closings::Every).await?;
    if closed_on.is_some_and(|day| clock::business_date(now) < retention::may_erase_from(day)) {
        return Ok(None);
    }
    let reach = Reach::OnlyTheAgency;
    let erased = erase(conn, workspace_id, contact_id, &deal_ids, &[], reach, now).await?;
    Ok(Some(erased))
}

/// What waits for the broker is erased, and the customer never arrives: without a package yet, an empty
/// one takes its place, so that no copy is made any more. The caller called `hold`.
pub async fn erase_what_waits(
    conn: &mut PgConnection,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, erased_at) \
         VALUES ($1, $2, $3, $4, $5, $5) ON CONFLICT (departure_id, contact_id) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    erase_package(conn, departed.workspace_id, departed.contact_id, now).await
}
