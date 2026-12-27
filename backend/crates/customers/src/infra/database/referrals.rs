use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::owned_properties::OwnedProperties;
use super::postgres_deal_query::IS_OPEN;
use super::scope::{sees_contact, sees_deal};
use super::stored;
use crate::application::repositories::traits::{
    ExportedMadeReferral, ExportedPropertyReferral, ExportedReferral, PropertyReferral,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::ReferralState;

/// The kinds of the history that speak of a referral. The chat does not read them.
pub const HISTORY_KINDS: &str = "('referral_changed', 'referral_removed')";

/// The state of `r`, from the deals that the user in the given parameter sees. A deal closed before the referral was
/// recorded does not count: by the day of the closing, which is typed, and in that same day by when it was recorded.
pub fn state(user: u8) -> String {
    let sees = sees_deal("d", user);
    format!(
        "(SELECT CASE WHEN r.invalidated_at IS NOT NULL THEN 'invalid' WHEN bool_or(mine.has_closed) THEN 'succeeded' \
         WHEN bool_or(mine.is_open) THEN 'in_progress' WHEN bool_or(mine.is_lost) THEN 'not_advanced' \
         ELSE 'received' END \
         FROM (SELECT {IS_OPEN} AS is_open, d.loss_reason IS NOT NULL AS is_lost, \
         coalesce(d.closed_on > day.recorded_on OR (d.closed_on = day.recorded_on AND EXISTS ( \
         SELECT 1 FROM customers.activities a WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id \
         AND a.kind = 'deal_closed' AND a.deleted_at IS NULL AND a.occurred_at >= r.recorded_at)), false) AS has_closed \
         FROM customers.deal_parties p \
         JOIN customers.deals d ON d.workspace_id = p.workspace_id AND d.id = p.deal_id \
         CROSS JOIN (SELECT (r.recorded_at AT TIME ZONE 'America/Sao_Paulo')::date AS recorded_on) day \
         WHERE p.workspace_id = r.workspace_id AND p.contact_id = r.contact_id AND d.deleted_at IS NULL \
         AND {sees}) mine)"
    )
}

pub fn parse_state(value: &str) -> Result<ReferralState, UseCaseError> {
    stored("referrals", ReferralState::parse(value))
}

/// The customers that `referrer` sent and that the member in the given parameter sees, as `r` and `referred`.
pub fn made_by(referrer: &str, member: u8) -> String {
    let sees = sees_contact("referred", member);
    format!(
        "FROM customers.referrals r JOIN customers.contacts referred \
         ON referred.workspace_id = r.workspace_id AND referred.id = r.contact_id \
         WHERE r.workspace_id = $1 AND r.referrer_id = {referrer} AND referred.deleted_at IS NULL AND {sees}"
    )
}

/// Every referral that the person made or received, by the id of who was referred, before the first change of any: two
/// customers may have referred each other. The history of both comes after, by id.
async fn hold(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    people: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT FROM customers.referrals WHERE workspace_id = $1 \
         AND (contact_id = ANY ($2) OR referrer_id = ANY ($2)) ORDER BY contact_id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(people)
    .execute(conn)
    .await?;
    Ok(())
}

/// The caller holds both customers. The older valid one stays, and one between the two is erased: nobody
/// refers themselves. Who merges changes the ones that move.
pub async fn merge(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    author_id: Uuid,
    kept: Uuid,
    removed: Uuid,
) -> Result<(), UseCaseError> {
    hold(conn, workspace_id, &[kept, removed]).await?;
    for sql in [
        "DELETE FROM customers.referrals \
         WHERE workspace_id = $1 AND contact_id IN ($2, $3) AND referrer_id IN ($2, $3)",
        "DELETE FROM customers.referrals r USING customers.referrals other \
         WHERE r.workspace_id = $1 AND other.workspace_id = $1 AND r.contact_id IN ($2, $3) \
         AND other.contact_id IN ($2, $3) AND r.contact_id <> other.contact_id \
         AND (r.invalidated_at IS NOT NULL, r.recorded_at, r.contact_id) \
             > (other.invalidated_at IS NOT NULL, other.recorded_at, other.contact_id)",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(kept)
            .bind(removed)
            .execute(&mut *conn)
            .await?;
    }
    for sql in [
        "UPDATE customers.referrals SET contact_id = $2, version = version + 1, \
         has_other_author = has_other_author OR recorded_by_user_id <> $4 \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.referrals SET referrer_id = $2, version = version + 1, \
         has_other_author = has_other_author OR recorded_by_user_id <> $4 \
         WHERE workspace_id = $1 AND referrer_id = $3",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(kept)
            .bind(removed)
            .bind(author_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// The records of the person in `$2`: the customer and the ones merged into them.
const PERSON: &str = "SELECT c.id FROM customers.contacts c WHERE c.workspace_id = $1 \
     AND (c.id = $2 OR c.merged_into_id = $2)";

/// The referral of who is erased goes, and the ones they made stay without what was typed. The history is of
/// `erase_history`.
pub async fn erase(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), UseCaseError> {
    let people: Vec<Uuid> = sqlx::query_scalar(PERSON)
        .bind(workspace_id)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
    hold(conn, workspace_id, &people).await?;
    for sql in [
        "DELETE FROM customers.referrals WHERE workspace_id = $1 AND contact_id = ANY ($2)",
        "UPDATE customers.referrals SET note = NULL, invalid_reason = NULL, version = version + 1 \
         WHERE workspace_id = $1 AND referrer_id = ANY ($2)",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(&people)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// What was typed in the history of the customer, and in the one of who they referred. In one statement, because
/// nothing indexes who a line mentions and the search reads the whole history of the account; and by id, after
/// `erase`, because the erasure of the other person changes the same lines.
pub async fn erase_history(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let sql = format!(
        "WITH held AS MATERIALIZED (SELECT id FROM customers.activities WHERE workspace_id = $1 \
         AND (contact_id = $2 OR (kind IN {HISTORY_KINDS} AND body IS NOT NULL \
         AND details -> 'referral' -> 'referrer_ids' ?| ARRAY(SELECT person.id::text FROM ({PERSON}) person))) \
         ORDER BY id FOR UPDATE) \
         UPDATE customers.activities a SET body = NULL, version = a.version + 1, updated_at = $3 \
         FROM held WHERE a.id = held.id"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(id)
        .bind(now)
        .execute(conn)
        .await?;
    Ok(())
}

/// The reason in `t`, unless it is of a referral by somebody that the member in the given parameter does not see.
pub fn exported_body(member: u8) -> String {
    let sees = sees_contact("c", member);
    format!(
        "CASE WHEN t.kind IN {HISTORY_KINDS} AND EXISTS (SELECT 1 \
         FROM jsonb_array_elements_text(t.details -> 'referral' -> 'referrer_ids') referrer (id) \
         JOIN customers.contacts c ON c.workspace_id = t.workspace_id AND c.id = referrer.id::uuid \
         WHERE NOT coalesce({sees}, false)) THEN NULL ELSE t.body END"
    )
}

/// Without a name: that there was a referral, and what was written about it when the reader sees who made it.
pub async fn received(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
) -> Result<Option<ExportedReferral>, UseCaseError> {
    let sees = sees_contact("referrer", 3);
    let found: Option<(OffsetDateTime, Option<String>, Option<String>)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.recorded_at, CASE WHEN {sees} THEN r.note END, \
             CASE WHEN {sees} THEN r.invalid_reason END \
             FROM customers.referrals r JOIN customers.contacts referrer \
             ON referrer.workspace_id = r.workspace_id AND referrer.id = r.referrer_id \
             WHERE r.workspace_id = $1 AND r.contact_id = $2"
        )))
        .bind(scope.workspace_id())
        .bind(contact_id)
        .bind(scope.only_member())
        .fetch_optional(conn)
        .await?;
    Ok(
        found.map(|(recorded_at, note, invalid_reason)| ExportedReferral {
            recorded_at,
            note,
            invalid_reason,
        }),
    )
}

pub async fn made(
    conn: &mut PgConnection,
    scope: Scope,
    referrer_id: Uuid,
) -> Result<Vec<ExportedMadeReferral>, UseCaseError> {
    let (state, made) = (state(4), made_by("$2", 3));
    let rows: Vec<(OffsetDateTime, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.recorded_at, {state} {made} ORDER BY r.recorded_at, r.contact_id"
    )))
    .bind(scope.workspace_id())
    .bind(referrer_id)
    .bind(scope.only_member())
    .bind(scope.only_user())
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(recorded_at, state)| {
            Ok(ExportedMadeReferral {
                recorded_at,
                state: parse_state(&state)?,
            })
        })
        .collect()
}

/// Of the properties: the ones of the person, whose texts come only when the reader sees everybody they are about, and
/// the ones that the person referred.
pub async fn of_properties(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    scope: Scope,
    contact_id: Uuid,
) -> Result<(Vec<ExportedPropertyReferral>, Vec<ExportedMadeReferral>), UseCaseError> {
    let (workspace_id, only_member) = (scope.workspace_id(), scope.only_member());
    let found = properties
        .export_referrals(&mut *conn, workspace_id, contact_id, only_member)
        .await?;
    let people = found.received.iter().flat_map(|referral| {
        let changed = referral.changed_referrers.iter().flatten();
        referral.referrer_id.iter().chain(changed)
    });
    let people: Vec<Uuid> = people.copied().collect();
    let sees = sees_contact("c", 3);
    let seen: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT c.id FROM customers.contacts c WHERE c.workspace_id = $1 AND c.id = ANY ($2) AND {sees}"
    )))
    .bind(workspace_id)
    .bind(people)
    .bind(only_member)
    .fetch_all(conn)
    .await?;
    let received = found.received.into_iter().map(|referral| {
        let PropertyReferral {
            export,
            referrer_id,
            changed_referrers,
        } = referral;
        let is_seen = referrer_id.is_none_or(|id| seen.contains(&id));
        let changes = export.changes.into_iter().zip(changed_referrers);
        ExportedPropertyReferral {
            note: export.note.filter(|_| is_seen),
            invalid_reason: export.invalid_reason.filter(|_| is_seen),
            changes: changes
                .filter(|(_, people)| people.iter().all(|id| seen.contains(id)))
                .map(|(text, _)| text)
                .collect(),
            ..export
        }
    });
    Ok((received.collect(), found.made))
}
