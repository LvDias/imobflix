//! Who referred a property is not one of its people: a merge, an erasure and an export reach them, and nothing waits
//! for them.

use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::super::property_row::stored;
use crate::enterprise::entities::{ReferralState, property_code};
use crate::enterprise::value_objects::Status;

/// Of a property that the person owns. `referrer_ids` are for the caller to decide who reads the texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedReferral {
    pub property_code: String,
    /// None when only the reasons of one that was removed are left.
    pub recorded_at: Option<OffsetDateTime>,
    pub note: Option<String>,
    pub invalid_reason: Option<String>,
    pub referrer_id: Option<Uuid>,
    pub changes: Vec<ReferralChangeReason>,
}

/// Why it changed or was removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferralChangeReason {
    pub text: String,
    pub referrer_ids: Vec<Uuid>,
}

/// None of the property: only the day and how it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SentReferral {
    pub recorded_at: OffsetDateTime,
    pub state: ReferralState,
}

/// Which properties: not one that left, and with `captor`, only the ones that they capture.
const READ: &str = "p.transferred_at IS NULL AND ($3::uuid IS NULL \
     OR (p.captor_member_id = $3 AND p.leaving_since IS NULL))";

#[derive(sqlx::FromRow)]
struct ReceivedRow {
    id: Uuid,
    code_number: i32,
    recorded_at: Option<OffsetDateTime>,
    note: Option<String>,
    invalid_reason: Option<String>,
    referrer_id: Option<Uuid>,
}

/// Of what the person owns, also removed, by code.
pub async fn export_received(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    captor: Option<Uuid>,
) -> Result<Vec<ReceivedReferral>, UseCaseError> {
    let rows: Vec<ReceivedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT p.id, p.code_number, r.recorded_at, r.note, r.invalid_reason, r.referrer_id \
         FROM properties.owners o \
         JOIN properties.properties p ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         LEFT JOIN properties.referrals r ON r.workspace_id = p.workspace_id AND r.property_id = p.id \
         WHERE o.workspace_id = $1 AND o.contact_id = $2 AND {READ} \
         AND (r.property_id IS NOT NULL OR EXISTS (SELECT 1 FROM properties.history h \
         WHERE h.workspace_id = p.workspace_id AND h.property_id = p.id AND h.referrer_ids IS NOT NULL)) \
         ORDER BY p.code_number"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .bind(captor)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let changes: Vec<(Uuid, String, Vec<Uuid>)> = sqlx::query_as(
        "SELECT property_id, referral_reason, referrer_ids FROM properties.history \
         WHERE workspace_id = $1 AND property_id = ANY ($2) AND referrer_ids IS NOT NULL \
         ORDER BY changed_at, id",
    )
    .bind(workspace_id)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    let received = rows.into_iter().map(|row| ReceivedReferral {
        property_code: property_code(row.code_number),
        recorded_at: row.recorded_at,
        note: row.note,
        invalid_reason: row.invalid_reason,
        referrer_id: row.referrer_id,
        changes: changes
            .iter()
            .filter(|(id, ..)| *id == row.id)
            .map(|(_, text, referrer_ids)| ReferralChangeReason {
                text: text.clone(),
                referrer_ids: referrer_ids.clone(),
            })
            .collect(),
    });
    Ok(received.collect())
}

pub async fn export_sent(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    captor: Option<Uuid>,
) -> Result<Vec<SentReferral>, UseCaseError> {
    let rows: Vec<(OffsetDateTime, String, bool)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.recorded_at, p.status, r.invalidated_at IS NOT NULL FROM properties.referrals r \
             JOIN properties.properties p ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
             WHERE r.workspace_id = $1 AND r.referrer_id = $2 AND p.deleted_at IS NULL AND {READ} \
             ORDER BY r.recorded_at, r.property_id"
        )))
        .bind(workspace_id)
        .bind(contact_id)
        .bind(captor)
        .fetch_all(conn)
        .await?;
    rows.into_iter()
        .map(|(recorded_at, status, is_invalid)| {
            let status = stored("properties.status", Status::parse(&status))?;
            Ok(SentReferral {
                recorded_at,
                state: ReferralState::of(status, is_invalid),
            })
        })
        .collect()
}

/// The caller holds both customers, and what the removed one owned already is of the one that stays. Nobody refers
/// what is theirs, so that referral is erased.
pub(super) async fn merge(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    [kept, removed]: [Uuid; 2],
) -> Result<(), UseCaseError> {
    for sql in [
        // By property, before the first change of any: another erasure may want the same ones.
        "SELECT FROM properties.referrals WHERE workspace_id = $1 AND referrer_id IN ($2, $3) \
         ORDER BY property_id FOR UPDATE",
        "DELETE FROM properties.referrals r USING properties.owners o \
         WHERE r.workspace_id = $1 AND r.referrer_id IN ($2, $3) \
         AND o.workspace_id = r.workspace_id AND o.property_id = r.property_id AND o.contact_id = $2",
        "UPDATE properties.referrals SET referrer_id = $2, version = version + 1 \
         WHERE workspace_id = $1 AND referrer_id = $3",
        "WITH held AS MATERIALIZED (SELECT id FROM properties.history \
         WHERE workspace_id = $1 AND referrer_ids @> ARRAY[$3::uuid] ORDER BY id FOR UPDATE) \
         UPDATE properties.history h SET referrer_ids = array_replace(h.referrer_ids, $3::uuid, $2::uuid) \
         FROM held WHERE h.id = held.id",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(kept)
            .bind(removed)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// What was typed about who is erased goes, and the property no longer keeps who they were. The referral of an
/// emptied property goes whole. The caller holds the emptied ones.
pub(super) async fn erase(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    referrer_id: Option<Uuid>,
    emptied: &[Uuid],
) -> Result<(), UseCaseError> {
    for sql in [
        // By property, before the first change of any, and then the history by id: two erasures may want the same ones.
        "SELECT FROM properties.referrals WHERE workspace_id = $1 \
         AND (referrer_id = $2 OR property_id = ANY ($3)) ORDER BY property_id FOR UPDATE",
        "UPDATE properties.referrals SET referrer_id = NULL, note = NULL, invalid_reason = NULL, \
         version = version + 1 WHERE workspace_id = $1 AND (referrer_id = $2 OR property_id = ANY ($3))",
        "WITH held AS MATERIALIZED (SELECT id FROM properties.history WHERE workspace_id = $1 \
         AND referrer_ids IS NOT NULL AND (referrer_ids @> ARRAY[$2::uuid] OR property_id = ANY ($3)) \
         ORDER BY id FOR UPDATE) \
         UPDATE properties.history h SET referral_reason = NULL, referrer_ids = NULL \
         FROM held WHERE h.id = held.id",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(referrer_id)
            .bind(emptied)
            .execute(&mut *conn)
            .await?;
    }
    sqlx::query(
        "DELETE FROM properties.referrals WHERE workspace_id = $1 AND property_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(emptied)
    .execute(conn)
    .await?;
    Ok(())
}

/// For who is erased by the term of who left, whose properties of the agency stay with it.
pub async fn erase_referrer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    erase(conn, workspace_id, Some(contact_id), &[]).await
}
