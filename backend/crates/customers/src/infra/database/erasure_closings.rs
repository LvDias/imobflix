use shared_kernel::{UseCaseError, clock};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::owner_notices::tell_member;
use crate::application::ports::AccountPeople;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Closing, OwnerNoticeKind};

/// Before the deal, as every write about a request does: the contacts come first. With the owners of its
/// property, who are not in the deal: all in this one query, in the order of their ids. Holding the
/// owners in another one, or after the deal, may end in a deadlock.
pub async fn hold_contacts(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_id: Uuid,
    owner_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT c.id FROM customers.contacts c WHERE c.workspace_id = $1 AND c.id IN ( \
         SELECT p.contact_id FROM customers.deal_parties p WHERE p.workspace_id = $1 AND p.deal_id = $2 \
         UNION ALL SELECT unnest($3::uuid[])) ORDER BY c.id FOR NO KEY UPDATE",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .bind(owner_ids)
    .execute(conn)
    .await?;
    Ok(())
}

/// The hour is the one of the record in the history, which is how `last_closing` finds both.
/// The open requests that this closing now holds, or asks about. The caller holds the contacts and
/// already closed the deal.
pub async fn record(
    conn: &mut PgConnection,
    scope: Scope,
    (deal_id, closing): (Uuid, Closing),
    (people, shown): (&AccountPeople, &[Uuid]),
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, UseCaseError> {
    let Some(who) = scope.agency_member() else {
        return Ok(Vec::new());
    };
    let request_ids: Vec<Uuid> = sqlx::query_scalar(
        "INSERT INTO customers.erasure_closings (workspace_id, request_id, deal_id, closing_id, \
         closed_by_member_id, recorded_at, confirmed_at, confirmed_by_member_id) \
         SELECT r.workspace_id, r.id, $2::uuid, $3::uuid, $4::uuid, coalesce((SELECT max(a.occurred_at) \
         FROM customers.activities a WHERE a.workspace_id = r.workspace_id AND a.deal_id = $2 \
         AND a.kind = 'deal_closed'), $5::timestamptz), \
         CASE WHEN born.confirmed THEN $5::timestamptz END, CASE WHEN born.confirmed THEN $4::uuid END \
         FROM customers.erasure_requests r CROSS JOIN LATERAL (SELECT $6::boolean AND r.id = ANY ($7) AND r.broker_member_id <> $4::uuid \
         AND r.closing_refused_at IS NULL AS confirmed) AS born \
         WHERE r.workspace_id = $1 AND r.status = 'open' AND EXISTS (SELECT FROM customers.deal_parties p \
         WHERE p.workspace_id = r.workspace_id AND p.deal_id = $2 AND p.contact_id = r.contact_id) \
         RETURNING request_id",
    )
    .bind(scope.workspace_id())
    .bind(deal_id)
    .bind(closing.id)
    .bind(who.id)
    .bind(now)
    .bind(who.is_manager)
    .bind(shown)
    .fetch_all(&mut *conn)
    .await?;
    let closed = Some(closing.id);
    ask(
        conn,
        scope.workspace_id(),
        &request_ids,
        closed,
        Some(who.id),
        people,
        now,
    )
    .await?;
    Ok(request_ids)
}

/// What nobody confirmed for the earlier requests of this customer, and is still closed, is asked
/// again for the new one.
pub async fn carry(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    (request_id, contact_id): (Uuid, Uuid),
    people: &AccountPeople,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.erasure_closings (workspace_id, request_id, deal_id, closing_id, \
         closed_by_member_id, recorded_at) \
         SELECT h.workspace_id, $2::uuid, h.deal_id, h.closing_id, h.closed_by_member_id, h.recorded_at \
         FROM customers.erasure_closings h JOIN customers.erasure_requests r ON r.id = h.request_id \
         JOIN customers.deals d ON d.workspace_id = h.workspace_id AND d.id = h.deal_id \
         AND d.closing_id = h.closing_id \
         WHERE r.workspace_id = $1 AND r.contact_id = $3 AND r.id <> $2 \
         GROUP BY h.workspace_id, h.deal_id, h.closing_id, h.closed_by_member_id, h.recorded_at \
         HAVING count(h.confirmed_at) = 0",
    )
    .bind(workspace_id)
    .bind(request_id)
    .bind(contact_id)
    .execute(&mut *conn)
    .await?;
    ask(conn, workspace_id, &[request_id], None, None, people, now).await
}

/// Opens the question of each request with a closing that waits, and tells who can answer it.
async fn ask(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    request_ids: &[Uuid],
    closing_id: Option<Uuid>,
    actor_id: Option<Uuid>,
    people: &AccountPeople,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let asked: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "UPDATE customers.erasure_requests r SET question_since = coalesce(question_since, $3), \
         question_told_on = $4 WHERE r.workspace_id = $1 AND r.id = ANY ($2) \
         AND r.closing_refused_at IS NULL AND EXISTS (SELECT FROM customers.erasure_closings h \
         WHERE h.request_id = r.id AND h.confirmed_at IS NULL AND ($5::uuid IS NULL OR h.closing_id = $5)) \
         RETURNING contact_id, broker_member_id, requested_by_member_id",
    )
    .bind(workspace_id)
    .bind(request_ids)
    .bind(now)
    .bind(clock::business_date(now))
    .bind(closing_id)
    .fetch_all(&mut *conn)
    .await?;
    for (contact_id, broker, asked_by) in asked {
        for member_id in people.who_answers(broker, asked_by) {
            let actor = actor_id.filter(|actor| *actor != member_id);
            let about = (OwnerNoticeKind::ErasureQuestion, actor);
            tell_member(conn, workspace_id, contact_id, member_id, about, now).await?;
        }
    }
    Ok(())
}

/// The requests that the closing of this deal, now reopened, held or asked about.
pub async fn end(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    closing_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    let request_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT h.request_id FROM customers.erasure_closings h \
         JOIN customers.erasure_requests r ON r.id = h.request_id \
         WHERE h.workspace_id = $1 AND h.closing_id = $2 AND r.status = 'open' ORDER BY h.request_id",
    )
    .bind(workspace_id)
    .bind(closing_id)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE customers.erasure_requests SET retained_until = NULL WHERE workspace_id = $1 AND id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(&request_ids)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE customers.erasure_requests r SET question_since = NULL, question_told_on = NULL \
         WHERE r.workspace_id = $1 AND r.id = ANY ($2) AND NOT EXISTS ( \
         SELECT FROM customers.erasure_closings h JOIN customers.deals d \
         ON d.workspace_id = h.workspace_id AND d.id = h.deal_id AND d.closing_id = h.closing_id \
         WHERE h.request_id = r.id AND h.confirmed_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(&request_ids)
    .execute(conn)
    .await?;
    Ok(request_ids)
}

/// The day of the last closing after the request that somebody confirmed and nobody reopened.
pub async fn last_confirmed(
    conn: &mut PgConnection,
    request_id: Uuid,
) -> Result<Option<Date>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT max(d.closed_on) FROM customers.erasure_closings h JOIN customers.deals d \
         ON d.workspace_id = h.workspace_id AND d.id = h.deal_id AND d.closing_id = h.closing_id \
         WHERE h.request_id = $1 AND h.confirmed_at IS NOT NULL",
    )
    .bind(request_id)
    .fetch_one(conn)
    .await?)
}

/// Whether an open question loses its last answer when this person stops being owner or admin.
pub async fn needs_answer_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
    other_managers: &[Uuid],
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.erasure_requests r WHERE r.workspace_id = $1 \
         AND r.status = 'open' AND r.question_since IS NOT NULL AND r.broker_member_id <> $2 \
         AND NOT EXISTS (SELECT FROM unnest($3::uuid[]) AS other(id) WHERE other.id <> r.broker_member_id))",
    )
    .bind(workspace_id)
    .bind(member_id)
    .bind(other_managers)
    .fetch_one(conn)
    .await?)
}
