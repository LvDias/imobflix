use shared_kernel::{Actor, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection};
use time::OffsetDateTime;
use uuid::Uuid;

use super::copy::{PropertyToCopy, RENTAL_IN_FORCE};
use super::linked_to;
use crate::application::audit::{captor_left, property_departed};
use crate::enterprise::entities::property_code;
use crate::enterprise::value_objects::{HistoryKind, Section};

/// One that the person who leaves captures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedProperty {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub city: String,
    pub is_of_the_agency: bool,
    pub is_removed: bool,
    pub has_rental_in_force: bool,
    pub has_private_notes: bool,
    /// Who owns it, authorized it, is in a rental of it or was paid by one.
    pub contact_ids: Vec<Uuid>,
    /// Changes with its data, files, authorizations and rentals, and not when a photo gets ready.
    pub mark: String,
}

#[derive(sqlx::FromRow)]
struct CapturedRow {
    id: Uuid,
    code_number: i32,
    title: String,
    city: String,
    is_of_the_agency: bool,
    is_removed: bool,
    has_rental_in_force: bool,
    has_private_notes: bool,
    contact_ids: Vec<Uuid>,
    mark: String,
}

/// By code. Without the ones of the broker that were emptied: there is nothing left to take.
pub async fn list_captured(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    captor: Uuid,
) -> Result<Vec<CapturedProperty>, UseCaseError> {
    let rows: Vec<CapturedRow> = sqlx::query_as(
        "SELECT p.id, p.code_number, p.title, p.city, p.belongs_to = 'agency' AS is_of_the_agency, \
         p.deleted_at IS NOT NULL AS is_removed, p.private_notes IS NOT NULL AS has_private_notes, \
         EXISTS (SELECT FROM properties.rentals r WHERE r.workspace_id = p.workspace_id \
         AND r.property_id = p.id AND r.ended_on IS NULL) AS has_rental_in_force, \
         ARRAY(SELECT o.contact_id FROM properties.owners o WHERE o.workspace_id = p.workspace_id \
         AND o.property_id = p.id \
         UNION SELECT s.contact_id FROM properties.authorizations a \
         JOIN properties.authorization_signers s ON s.workspace_id = a.workspace_id AND s.authorization_id = a.id \
         WHERE a.workspace_id = p.workspace_id AND a.property_id = p.id \
         UNION SELECT t.contact_id FROM properties.rentals r \
         JOIN properties.rental_parties t ON t.workspace_id = r.workspace_id AND t.rental_id = r.id \
         WHERE r.workspace_id = p.workspace_id AND r.property_id = p.id \
         UNION SELECT m.contact_id FROM properties.rentals r \
         JOIN properties.rental_month_records m ON m.workspace_id = r.workspace_id AND m.rental_id = r.id \
         WHERE r.workspace_id = p.workspace_id AND r.property_id = p.id AND m.contact_id IS NOT NULL \
         ORDER BY 1) AS contact_ids, \
         md5(concat_ws('|', p.version, p.photos_version, \
         (SELECT string_agg(d.id::text, ',' ORDER BY d.id) FROM properties.documents d \
         WHERE d.workspace_id = p.workspace_id AND d.property_id = p.id), \
         (SELECT string_agg(a.id || ':' || a.version, ',' ORDER BY a.id) FROM properties.authorizations a \
         WHERE a.workspace_id = p.workspace_id AND a.property_id = p.id), \
         (SELECT string_agg(r.id || ':' || r.version, ',' ORDER BY r.id) FROM properties.rentals r \
         WHERE r.workspace_id = p.workspace_id AND r.property_id = p.id), \
         (SELECT string_agg(f.id::text, ',' ORDER BY f.id) FROM properties.rentals r \
         JOIN properties.rental_files f ON f.workspace_id = r.workspace_id AND f.rental_id = r.id \
         WHERE r.workspace_id = p.workspace_id AND r.property_id = p.id))) AS mark \
         FROM properties.properties p WHERE p.workspace_id = $1 AND p.captor_member_id = $2 \
         AND p.leaving_since IS NULL AND (p.belongs_to = 'agency' OR p.anonymized_at IS NULL) \
         ORDER BY p.code_number",
    )
    .bind(workspace_id)
    .bind(captor)
    .fetch_all(conn)
    .await?;
    let captured = rows.into_iter().map(|row| CapturedProperty {
        id: row.id,
        code: property_code(row.code_number),
        title: row.title,
        city: row.city,
        is_of_the_agency: row.is_of_the_agency,
        is_removed: row.is_removed,
        has_rental_in_force: row.has_rental_in_force,
        has_private_notes: row.has_private_notes,
        contact_ids: row.contact_ids,
        mark: row.mark,
    });
    Ok(captured.collect())
}

pub struct CaptorLeaving<'a> {
    pub departure_id: Uuid,
    pub captor: Uuid,
    /// Of the broker, and nobody in them is held.
    pub going: &'a [Uuid],
    /// Of the broker too, until the last hold of who is in them ends.
    pub waiting: &'a [Uuid],
    pub now: OffsetDateTime,
}

/// The caller called `lock_for_departure`, and read `list_captured` after it. The removed ones of the broker
/// go nowhere, and nobody restores them: they would come back without a captor.
pub async fn captor_leaves(
    conn: &mut PgConnection,
    actor: &Actor,
    leaving: CaptorLeaving<'_>,
) -> Result<(), UseCaseError> {
    let CaptorLeaving {
        departure_id,
        captor,
        going,
        waiting,
        now,
    } = leaving;
    let workspace_id = actor.workspace_id();
    sqlx::query(
        "UPDATE properties.properties SET leaving_since = $4, \
         transferred_at = CASE WHEN id = ANY ($3) THEN $4 END, version = version + 1, updated_at = $4 \
         WHERE workspace_id = $1 AND captor_member_id = $2 AND belongs_to = 'captor' \
         AND anonymized_at IS NULL AND leaving_since IS NULL",
    )
    .bind(workspace_id)
    .bind(captor)
    .bind(going)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO properties.departure_properties (workspace_id, departure_id, property_id, left_at) \
         SELECT $1, $2, id, CASE WHEN id = ANY ($3) THEN $5::timestamptz END \
         FROM unnest($3::uuid[] || $4::uuid[]) AS id",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(going)
    .bind(waiting)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    // Nobody could answer what they asked, nor what was asked about a property that they captured.
    sqlx::query(
        "UPDATE properties.side_requests SET status = 'cancelled', answered_at = $4, answered_by_member_id = $3 \
         WHERE workspace_id = $1 AND $2 IN (captor_member_id, requested_by_member_id) AND status = 'open'",
    )
    .bind(workspace_id)
    .bind(captor)
    .bind(actor.agency_member_id())
    .bind(now)
    .execute(&mut *conn)
    .await?;
    let mut without_captor: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE properties.properties SET captor_member_id = NULL, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND captor_member_id = $2 AND belongs_to = 'agency' RETURNING id",
    )
    .bind(workspace_id)
    .bind(captor)
    .bind(now)
    .fetch_all(&mut *conn)
    .await?;
    without_captor.sort_unstable();
    if !without_captor.is_empty() {
        let ids: Vec<Uuid> = without_captor.iter().map(|_| Uuid::now_v7()).collect();
        let author = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        sqlx::query(
            "INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, \
             changed_by_member_id, changed_at) \
             SELECT line.id, $1, line.property_id, $4, ARRAY[$5], $6, $7 \
             FROM unnest($2::uuid[], $3::uuid[]) AS line (id, property_id)",
        )
        .bind(workspace_id)
        .bind(ids)
        .bind(&without_captor)
        .bind(HistoryKind::Updated.as_str())
        .bind(Section::Captor.as_str())
        .bind(author)
        .bind(now)
        .execute(&mut *conn)
        .await?;
    }

    let mut events = Vec::new();
    for (ids, status) in [(going, "left"), (waiting, "held")] {
        for id in ids {
            events.push(property_departed(actor, *id, departure_id, status)?);
        }
    }
    if !without_captor.is_empty() {
        events.push(captor_left(actor, departure_id, captor, &without_captor)?);
    }
    outbox::publish_all(conn, &events).await
}

/// At the end of a hold: the property the deal sells and every one that waits in these departures, in one statement
/// by id. In two, two closings could each hold what the other sells. The caller holds the customers and the deal.
pub async fn lock_waiting(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    departure_ids: &[Uuid],
    sold: Option<Uuid>,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.properties WHERE workspace_id = $1 AND id IN (SELECT $3::uuid \
         UNION ALL SELECT property_id FROM properties.departure_properties \
         WHERE workspace_id = $1 AND departure_id = ANY ($2) AND left_at IS NULL) ORDER BY id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(departure_ids)
    .bind(sold)
    .execute(conn)
    .await?;
    Ok(())
}

/// Of a waiting property `p` and its row `d` in the departure $2: nobody of $3 is in it. One that was emptied
/// meanwhile goes too, or it would wait for ever.
fn waits_for_nobody() -> String {
    format!(
        "p.workspace_id = d.workspace_id AND p.id = d.property_id AND d.workspace_id = $1 \
         AND d.departure_id = $2 AND d.left_at IS NULL AND NOT ({})",
        linked_to("$3")
    )
}

/// Whether `waiting_leave` would take one, once only `held` are still held by this departure.
pub async fn would_waiting_leave(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    departure_id: Uuid,
    held: &[Uuid],
) -> Result<bool, UseCaseError> {
    let leaves = format!(
        "SELECT EXISTS (SELECT FROM properties.departure_properties d, properties.properties p WHERE {})",
        waits_for_nobody()
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(leaves))
        .bind(workspace_id)
        .bind(departure_id)
        .bind(held)
        .fetch_one(conn)
        .await?)
}

/// The ones of this departure with none of `held` in them leave, and the answer is whether any did. The caller
/// called `lock_waiting`, and read `held` after it.
pub async fn waiting_leave(
    conn: &mut PgConnection,
    actor: &Actor,
    departure_id: Uuid,
    held: &[Uuid],
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let leaves = format!(
        "UPDATE properties.departure_properties d SET left_at = $4 FROM properties.properties p WHERE {} \
         RETURNING d.property_id",
        waits_for_nobody()
    );
    let mut going: Vec<Uuid> = sqlx::query_scalar(AssertSqlSafe(leaves))
        .bind(workspace_id)
        .bind(departure_id)
        .bind(held)
        .bind(now)
        .fetch_all(&mut *conn)
        .await?;
    if going.is_empty() {
        return Ok(false);
    }
    going.sort_unstable();
    sqlx::query(
        "UPDATE properties.properties SET transferred_at = $3, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(&going)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    let events: Vec<_> = going
        .iter()
        .map(|id| property_departed(actor, *id, departure_id, "left"))
        .collect::<Result<_, _>>()?;
    outbox::publish_all(conn, &events).await?;
    Ok(true)
}

/// Nothing else is said, so the page does not change when the agency erases what it kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartedProperty {
    pub code: String,
    pub has_left: bool,
    /// The property and its code in the individual account.
    pub arrived_as: Option<(Uuid, String)>,
}

/// By code.
pub async fn list_departed(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    departure_id: Uuid,
) -> Result<Vec<DepartedProperty>, UseCaseError> {
    let rows: Vec<(i32, bool, Option<Uuid>, Option<i32>)> = sqlx::query_as(
        "SELECT p.code_number, d.left_at IS NOT NULL, there.id, there.code_number \
         FROM properties.departure_properties d \
         JOIN properties.properties p ON p.workspace_id = d.workspace_id AND p.id = d.property_id \
         LEFT JOIN properties.departure_packages k ON k.workspace_id = d.workspace_id AND k.property_id = d.property_id \
         LEFT JOIN properties.properties there ON there.id = k.arrived_as \
         WHERE d.workspace_id = $1 AND d.departure_id = $2 ORDER BY p.code_number",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .fetch_all(conn)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(number, has_left, id, there)| DepartedProperty {
            code: property_code(number),
            has_left,
            arrived_as: id.zip(there.map(property_code)),
        })
        .collect())
}

/// Of each departure: how many there are, how many arrived, and since when the oldest copy waits. One with somebody of
/// `kept` in it is not late: it waits for them.
pub async fn on_the_way(
    conn: &mut PgConnection,
    departure_ids: &[Uuid],
    kept: &[Uuid],
) -> Result<Vec<(Uuid, i64, i64, Option<OffsetDateTime>)>, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT d.departure_id, count(*), count(k.arrived_at), min(k.checked_at) FILTER (WHERE k.content IS NOT NULL \
         AND NOT EXISTS (SELECT FROM properties.departure_package_people q \
         WHERE q.package_id = k.id AND q.contact_id = ANY ($2))) \
         FROM properties.departure_properties d LEFT JOIN properties.departure_packages k \
         ON k.workspace_id = d.workspace_id AND k.property_id = d.property_id \
         WHERE d.departure_id = ANY ($1) GROUP BY d.departure_id",
    )
    .bind(departure_ids)
    .bind(kept)
    .fetch_all(conn)
    .await?)
}

/// Whether a property that left in one of these departures did not arrive. One that was erased counts too, or an
/// e-mail without the sentence would tell of the erasure.
pub async fn wait_for_who_left(
    conn: &mut PgConnection,
    departure_ids: &[Uuid],
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM properties.departure_properties d LEFT JOIN properties.departure_packages k \
         ON k.workspace_id = d.workspace_id AND k.property_id = d.property_id \
         WHERE d.departure_id = ANY ($1) AND d.left_at IS NOT NULL AND k.arrived_at IS NULL)",
    )
    .bind(departure_ids)
    .fetch_one(conn)
    .await?)
}

/// The properties of a broker who left that name this person and have nothing stored outside yet: erasing them would
/// destroy what is of the broker.
pub async fn list_only_copies(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<PropertyToCopy>, UseCaseError> {
    let named = format!(
        "SELECT d.workspace_id, d.departure_id, d.property_id, {RENTAL_IN_FORCE} AS has_rental_in_force \
         FROM properties.departure_properties d JOIN properties.properties p \
         ON p.workspace_id = d.workspace_id AND p.id = d.property_id \
         WHERE d.workspace_id = $1 AND p.anonymized_at IS NULL AND ({}) AND NOT EXISTS ( \
         SELECT FROM properties.departure_packages k WHERE k.workspace_id = d.workspace_id AND k.property_id = d.property_id) \
         ORDER BY d.property_id",
        linked_to("$2")
    );
    Ok(sqlx::query_as(AssertSqlSafe(named))
        .bind(workspace_id)
        .bind([contact_id].as_slice())
        .fetch_all(conn)
        .await?)
}
