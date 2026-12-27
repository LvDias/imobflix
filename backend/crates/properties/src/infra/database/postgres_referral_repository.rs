use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::owner_lock::{OwnerLock, has_all};
use super::property_row::stored;
use super::seen_by::{bind_seen, seen as seen_by};
use super::write_door::{WriteDoor, lock_property};
use crate::application::people::Entering;
use crate::application::repositories::traits::{
    ReferralChange, ReferralRepository, ReferralUpdate, ReferredProperties, ReferredProperty,
    StoredReferral,
};
use crate::application::scope::SeenBy;
use crate::enterprise::entities::{ReferralState, property_code};
use crate::enterprise::value_objects::{HistoryKind, Section, Status};

const UNKNOWN_REFERRER: &str = "Escolha quem indicou entre os seus clientes.";
const OWNS_IT: &str = "Esta pessoa é proprietária do imóvel. Escolha outra.";

pub struct PostgresReferralRepository {
    pool: PgPool,
    door: WriteDoor,
    owner_lock: Arc<dyn OwnerLock>,
}

impl PostgresReferralRepository {
    pub fn new(door: WriteDoor, owner_lock: Arc<dyn OwnerLock>) -> Self {
        Self {
            pool: door.pool.clone(),
            door,
            owner_lock,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ReferralRow {
    version: i64,
    referrer_id: Option<Uuid>,
    note: Option<String>,
    is_invalid: bool,
    invalid_reason: Option<String>,
    recorded_at: OffsetDateTime,
    recorded_by_member_id: Uuid,
    registered_on: Option<Date>,
    is_over_12_months: bool,
}

/// The properties that the person in $2 referred and that the reader sees, as `r` and `p`.
fn referred() -> String {
    format!(
        "FROM properties.referrals r \
         JOIN properties.properties p ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
         WHERE r.workspace_id = $1 AND r.referrer_id = $2 AND p.deleted_at IS NULL AND {}",
        seen_by("p", 3)
    )
}

#[async_trait]
impl ReferralRepository for PostgresReferralRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<StoredReferral>, UseCaseError> {
        let row: Option<ReferralRow> = sqlx::query_as(
            "SELECT r.version, r.referrer_id, r.note, r.invalidated_at IS NOT NULL AS is_invalid, \
             r.invalid_reason, r.recorded_at, r.recorded_by_member_id, \
             r.recorded_at <= now() - interval '12 months' AS is_over_12_months, \
             CASE WHEN (p.created_at AT TIME ZONE 'America/Sao_Paulo')::date \
             < (r.recorded_at AT TIME ZONE 'America/Sao_Paulo')::date \
             THEN (p.created_at AT TIME ZONE 'America/Sao_Paulo')::date END AS registered_on \
             FROM properties.referrals r \
             JOIN properties.properties p ON p.workspace_id = r.workspace_id AND p.id = r.property_id \
             WHERE r.workspace_id = $1 AND r.property_id = $2",
        )
        .bind(workspace_id)
        .bind(property_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| StoredReferral {
            version: row.version,
            referrer_id: row.referrer_id,
            note: row.note,
            is_invalid: row.is_invalid,
            invalid_reason: row.invalid_reason,
            recorded_at: row.recorded_at,
            recorded_by_member_id: row.recorded_by_member_id,
            registered_on: row.registered_on,
            is_over_12_months: row.is_over_12_months,
        }))
    }

    async fn save(&self, update: ReferralUpdate<'_>) -> Result<(), UseCaseError> {
        let (writer, property_id) = (update.writer, update.property_id);
        let workspace_id = writer.actor.workspace_id();
        let mut tx = self.door.open(writer.actor).await?;
        if let ReferralChange::Save { referrer_id, .. } = &update.change {
            let entering = Entering {
                seen: vec![*referrer_id],
                referred: Vec::new(),
            };
            let held = self.owner_lock.hold(&mut tx, writer.actor, &entering);
            if !has_all(&held.await?, &entering.seen) {
                return Err(UseCaseError::validation("referrer_id", UNKNOWN_REFERRER));
            }
        }
        if lock_property(&mut tx, writer, property_id).await?.is_closed {
            return Err(UseCaseError::NotFound("property"));
        }
        if let ReferralChange::Save { referrer_id, .. } = &update.change {
            let is_owner: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM properties.owners \
                 WHERE workspace_id = $1 AND property_id = $2 AND contact_id = $3)",
            )
            .bind(workspace_id)
            .bind(property_id)
            .bind(referrer_id)
            .fetch_one(&mut *tx)
            .await?;
            if is_owner {
                return Err(UseCaseError::validation("referrer_id", OWNS_IT));
            }
        }
        let is_removal = matches!(update.change, ReferralChange::Remove);
        // No row changes when somebody else changed it since it was read.
        let changed = match (update.change, update.version) {
            (ReferralChange::Save { referrer_id, note }, None) => {
                sqlx::query(
                    "INSERT INTO properties.referrals \
                     (workspace_id, property_id, referrer_id, note, recorded_at, recorded_by_member_id) \
                     VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (workspace_id, property_id) DO NOTHING",
                )
                .bind(workspace_id)
                .bind(property_id)
                .bind(referrer_id)
                .bind(note)
                .bind(clock::now())
                .bind(update.member_id)
                .execute(&mut *tx)
                .await?
            }
            (ReferralChange::Save { referrer_id, note }, version) => {
                // Not valid was said of the one before.
                sqlx::query(
                    "UPDATE properties.referrals SET referrer_id = $4, note = $5, version = version + 1, \
                     invalidated_at = CASE WHEN referrer_id = $4 THEN invalidated_at END, \
                     invalid_reason = CASE WHEN referrer_id = $4 THEN invalid_reason END \
                     WHERE workspace_id = $1 AND property_id = $2 AND version = $3",
                )
                .bind(workspace_id)
                .bind(property_id)
                .bind(version)
                .bind(referrer_id)
                .bind(note)
                .execute(&mut *tx)
                .await?
            }
            (ReferralChange::Remove, version) => {
                sqlx::query(
                    "DELETE FROM properties.referrals \
                     WHERE workspace_id = $1 AND property_id = $2 AND version = $3",
                )
                .bind(workspace_id)
                .bind(property_id)
                .bind(version)
                .execute(&mut *tx)
                .await?
            }
            (ReferralChange::SetValidity(invalid_reason), version) => {
                sqlx::query(
                    "UPDATE properties.referrals SET invalid_reason = $4, version = version + 1, \
                     invalidated_at = CASE WHEN $4::text IS NOT NULL THEN $5 END \
                     WHERE workspace_id = $1 AND property_id = $2 AND version = $3",
                )
                .bind(workspace_id)
                .bind(property_id)
                .bind(version)
                .bind(invalid_reason)
                .bind(clock::now())
                .execute(&mut *tx)
                .await?
            }
        };
        if changed.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("referral".into()));
        }
        if is_removal || update.reason.is_some() {
            let (text, referrer_ids) = update
                .reason
                .map(|reason| (reason.text, reason.referrer_ids))
                .unzip();
            sqlx::query(
                "INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, \
                 changed_by_member_id, changed_at, referral_reason, referrer_ids) \
                 VALUES ($1, $2, $3, $4, ARRAY[$5], $6, now(), $7, $8)",
            )
            .bind(Uuid::now_v7())
            .bind(workspace_id)
            .bind(property_id)
            .bind(HistoryKind::Updated.as_str())
            .bind(Section::Referral.as_str())
            .bind(update.member_id)
            .bind(text)
            .bind(referrer_ids)
            .execute(&mut *tx)
            .await?;
        }
        outbox::publish(&mut tx, &update.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_properties(
        &self,
        seen: SeenBy,
        referrer_id: Uuid,
        page: PageRequest,
    ) -> Result<ReferredProperties, UseCaseError> {
        let referred = referred();
        let counts = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT count(*), count(*) FILTER (WHERE r.invalidated_at IS NULL \
             AND p.status IN ('sold', 'rented')) {referred}"
        )))
        .bind(seen.workspace_id)
        .bind(referrer_id);
        let (total, succeeded): (i64, i64) = bind_seen!(counts, seen).fetch_one(&self.pool).await?;
        let rows = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT p.id, p.code_number, p.title, r.recorded_at, p.status, r.invalidated_at IS NOT NULL \
             {referred} ORDER BY r.recorded_at DESC, p.id DESC LIMIT $5 OFFSET $6"
        )))
        .bind(seen.workspace_id)
        .bind(referrer_id);
        let rows: Vec<(Uuid, i32, String, OffsetDateTime, String, bool)> = bind_seen!(rows, seen)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let read =
            |(id, code_number, title, recorded_at, status, is_invalid): (_, _, _, _, String, _)| {
                let status = stored("properties.status", Status::parse(&status))?;
                Ok(ReferredProperty {
                    id,
                    code: property_code(code_number),
                    title,
                    recorded_at,
                    state: ReferralState::of(status, is_invalid),
                })
            };
        Ok(ReferredProperties {
            data: rows
                .into_iter()
                .map(read)
                .collect::<Result<_, UseCaseError>>()?,
            total: total.unsigned_abs(),
            succeeded: succeeded.unsigned_abs(),
        })
    }
}
