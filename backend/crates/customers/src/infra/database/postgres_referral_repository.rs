#[cfg(test)]
mod tests;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::membership;
use super::ownership_requests::add_history;
use super::referrals::{made_by, parse_state, state};
use super::scope::sees_contact;
use crate::application::repositories::traits::{
    MadeReferral, MadeReferralCounts, Referral, ReferralAudit, ReferralChange, ReferralRepository,
    ReferralStep, ReferralToSave, Referrer, ShownReferral,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::HistoryChange;

const HIDDEN: &str = "A indicação deste cliente já foi registrada e você não pode mudar. Fale com o titular ou um administrador da conta.";
const UNKNOWN_REFERRER: &str = "Escolha quem indicou entre os seus clientes.";

pub struct PostgresReferralRepository {
    pool: PgPool,
}

impl PostgresReferralRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ReferralRow {
    version: i64,
    state: String,
    referrer_id: Uuid,
    referrer_name: String,
    is_seen: bool,
    is_referrer_live: bool,
    has_left: bool,
    note: Option<String>,
    invalid_reason: Option<String>,
    recorded_at: OffsetDateTime,
    recorded_by_user_id: Uuid,
    registered_on: Option<Date>,
    is_old: bool,
}

impl TryFrom<ReferralRow> for ShownReferral {
    type Error = UseCaseError;

    fn try_from(row: ReferralRow) -> Result<Self, Self::Error> {
        if !row.is_seen {
            return Ok(Self::Hidden);
        }
        let state = parse_state(&row.state)?;
        // Who left with a broker took their data: only the titular and the admins read this line.
        Ok(Self::Whole(Box::new(Referral {
            version: row.version,
            state,
            referrer: Referrer {
                id: row.is_referrer_live.then_some(row.referrer_id),
                name: row.referrer_name,
            },
            note: row.note.filter(|_| !row.has_left),
            invalid_reason: row.invalid_reason.filter(|_| !row.has_left),
            recorded_at: row.recorded_at,
            recorded_by: row.recorded_by_user_id,
            registered_on: row.registered_on,
            is_old: row.is_old,
        })))
    }
}

/// Whether the reader sees who referred. Who left with a broker is seen, without the data, by who sees everything.
fn sees_referrer(member: u8) -> String {
    let sees = sees_contact("referrer", member);
    format!("(${member}::uuid IS NULL OR coalesce({sees}, false))")
}

async fn require_contact(
    conn: &mut PgConnection,
    scope: Scope,
    id: Uuid,
) -> Result<(), UseCaseError> {
    let sees = sees_contact("c", 3);
    let is_seen: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM customers.contacts c \
         WHERE c.workspace_id = $1 AND c.id = $2 AND c.deleted_at IS NULL AND {sees})"
    )))
    .bind(scope.workspace_id())
    .bind(id)
    .bind(scope.only_member())
    .fetch_one(conn)
    .await?;
    if is_seen {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("contact"))
    }
}

#[derive(sqlx::FromRow)]
struct HeldContact {
    id: Uuid,
    is_live: bool,
    is_seen: bool,
}

/// All in one statement, by id, as the merge and the erasure take them. The customer has to be one that the scope
/// sees, and the caller decides about who referred.
async fn hold(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    referrer_id: Option<Uuid>,
) -> Result<Vec<HeldContact>, UseCaseError> {
    let sees = sees_contact("c", 3);
    let ids: Vec<Uuid> = [Some(contact_id), referrer_id]
        .into_iter()
        .flatten()
        .collect();
    let held: Vec<HeldContact> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id, c.deleted_at IS NULL AS is_live, \
         coalesce({sees}, false) AS is_seen FROM customers.contacts c \
         WHERE c.workspace_id = $1 AND c.id = ANY ($2) ORDER BY c.id FOR SHARE"
    )))
    .bind(scope.workspace_id())
    .bind(ids)
    .bind(scope.only_member())
    .fetch_all(conn)
    .await?;
    let is_there = |one: &HeldContact| one.id == contact_id && one.is_live && one.is_seen;
    if held.iter().any(is_there) {
        Ok(held)
    } else {
        Err(UseCaseError::NotFound("contact"))
    }
}

#[derive(sqlx::FromRow)]
struct CurrentReferral {
    version: i64,
    referrer_id: Uuid,
    is_invalid: bool,
    is_seen: bool,
}

/// The caller holds the customer.
async fn lock_current(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
) -> Result<Option<CurrentReferral>, UseCaseError> {
    let sees = sees_referrer(3);
    let current: Option<CurrentReferral> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.version, r.referrer_id, r.invalidated_at IS NOT NULL AS is_invalid, {sees} AS is_seen \
         FROM customers.referrals r JOIN customers.contacts referrer \
         ON referrer.workspace_id = r.workspace_id AND referrer.id = r.referrer_id \
         WHERE r.workspace_id = $1 AND r.contact_id = $2 FOR UPDATE OF r"
    )))
    .bind(scope.workspace_id())
    .bind(contact_id)
    .bind(scope.only_member())
    .fetch_optional(conn)
    .await?;
    if current.as_ref().is_some_and(|referral| !referral.is_seen) {
        return Err(UseCaseError::Refused(HIDDEN.into()));
    }
    Ok(current)
}

fn changed_meanwhile() -> UseCaseError {
    UseCaseError::Conflict("referral".into())
}

async fn lock_version(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    version: i64,
) -> Result<CurrentReferral, UseCaseError> {
    lock_current(conn, scope, contact_id)
        .await?
        .filter(|current| current.version == version)
        .ok_or_else(changed_meanwhile)
}

async fn finish(
    mut tx: Transaction<'static, Postgres>,
    change: ReferralChange,
    audit: ReferralAudit<'_>,
) -> Result<(), UseCaseError> {
    outbox::publish(&mut tx, &audit(change)?).await?;
    tx.commit().await?;
    Ok(())
}

#[async_trait]
impl ReferralRepository for PostgresReferralRepository {
    async fn find(
        &self,
        scope: Scope,
        contact_id: Uuid,
    ) -> Result<Option<ShownReferral>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        require_contact(&mut conn, scope, contact_id).await?;
        let (state, sees) = (state(4), sees_referrer(3));
        let row: Option<ReferralRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT found.*, state = 'in_progress' AND recorded_at <= now() - interval '12 months' AS is_old \
             FROM (SELECT r.version, {state} AS state, r.referrer_id, {sees} AS is_seen, \
             CASE WHEN referrer.transferred_at IS NOT NULL AND referrer.anonymized_at IS NULL \
             THEN 'Cliente que saiu da imobiliária' ELSE referrer.name END AS referrer_name, \
             referrer.deleted_at IS NULL AND referrer.transferred_at IS NULL AS is_referrer_live, \
             referrer.transferred_at IS NOT NULL AS has_left, \
             r.note, r.invalid_reason, r.recorded_at, r.recorded_by_user_id, \
             CASE WHEN (c.created_at AT TIME ZONE 'America/Sao_Paulo')::date \
             < (r.recorded_at AT TIME ZONE 'America/Sao_Paulo')::date \
             THEN (c.created_at AT TIME ZONE 'America/Sao_Paulo')::date END AS registered_on \
             FROM customers.referrals r \
             JOIN customers.contacts c ON c.workspace_id = r.workspace_id AND c.id = r.contact_id \
             JOIN customers.contacts referrer \
             ON referrer.workspace_id = r.workspace_id AND referrer.id = r.referrer_id \
             WHERE r.workspace_id = $1 AND r.contact_id = $2) found"
        )))
        .bind(scope.workspace_id())
        .bind(contact_id)
        .bind(scope.only_member())
        .bind(scope.only_user())
        .fetch_optional(&mut *conn)
        .await?;
        row.map(TryInto::try_into).transpose()
    }

    async fn save(
        &self,
        scope: Scope,
        author_id: Uuid,
        referral: ReferralToSave,
        audit: ReferralAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let ReferralToSave {
            contact_id,
            referrer_id,
            note,
            version,
            reason,
        } = referral;
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let held = hold(&mut tx, scope, contact_id, Some(referrer_id)).await?;
        let current = lock_current(&mut tx, scope, contact_id).await?;
        if current.as_ref().map(|current| current.version) != version {
            return Err(changed_meanwhile());
        }
        let previous = current.map(|current| current.referrer_id);
        let is_same = previous == Some(referrer_id);
        let may_refer = |one: &HeldContact| one.id == referrer_id && one.is_seen && one.is_live;
        if referrer_id == contact_id || !held.iter().any(may_refer) {
            return Err(UseCaseError::validation("referrer_id", UNKNOWN_REFERRER));
        }
        let step = match previous {
            None => ReferralStep::Recorded,
            Some(_) if is_same => ReferralStep::NoteChanged,
            Some(_) => ReferralStep::Changed,
        };
        match previous {
            None => {
                // Somebody else may have recorded one since the reading above, which had no row to lock.
                let recorded = sqlx::query(
                    "INSERT INTO customers.referrals \
                     (workspace_id, contact_id, referrer_id, note, recorded_at, recorded_by_user_id) \
                     VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (workspace_id, contact_id) DO NOTHING",
                )
                .bind(workspace_id)
                .bind(contact_id)
                .bind(referrer_id)
                .bind(note)
                .bind(clock::now())
                .bind(author_id)
                .execute(&mut *tx)
                .await?;
                if recorded.rows_affected() == 0 {
                    return Err(changed_meanwhile());
                }
            }
            Some(previous) => {
                if !is_same {
                    let reason = reason.ok_or_else(|| {
                        UseCaseError::validation("reason", "Conte o motivo da troca.")
                    })?;
                    let change = HistoryChange::ReferralChanged {
                        contact_id,
                        referrer_ids: vec![previous, referrer_id],
                        reason: Some(reason),
                    };
                    add_history(&mut tx, workspace_id, Some(author_id), change).await?;
                }
                // Not valid was said of the one before.
                sqlx::query(
                    "UPDATE customers.referrals SET referrer_id = $3, note = $4, version = version + 1, \
                     invalidated_at = CASE WHEN referrer_id = $3 THEN invalidated_at END, \
                     invalid_reason = CASE WHEN referrer_id = $3 THEN invalid_reason END, \
                     has_other_author = has_other_author OR recorded_by_user_id <> $5 \
                     WHERE workspace_id = $1 AND contact_id = $2",
                )
                .bind(workspace_id)
                .bind(contact_id)
                .bind(referrer_id)
                .bind(note)
                .bind(author_id)
                .execute(&mut *tx)
                .await?;
            }
        }
        let change = ReferralChange {
            contact_id,
            step,
            previous_referrer_id: previous.filter(|_| !is_same),
            referrer_id: Some(referrer_id),
        };
        finish(tx, change, audit).await
    }

    async fn remove(
        &self,
        scope: Scope,
        author_id: Uuid,
        contact_id: Uuid,
        version: i64,
        reason: String,
        audit: ReferralAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        hold(&mut tx, scope, contact_id, None).await?;
        let current = lock_version(&mut tx, scope, contact_id, version).await?;
        sqlx::query("DELETE FROM customers.referrals WHERE workspace_id = $1 AND contact_id = $2")
            .bind(workspace_id)
            .bind(contact_id)
            .execute(&mut *tx)
            .await?;
        let removed = HistoryChange::ReferralRemoved {
            contact_id,
            referrer_ids: vec![current.referrer_id],
            reason: Some(reason),
        };
        add_history(&mut tx, workspace_id, Some(author_id), removed).await?;
        let change = ReferralChange {
            contact_id,
            step: ReferralStep::Removed,
            previous_referrer_id: Some(current.referrer_id),
            referrer_id: None,
        };
        finish(tx, change, audit).await
    }

    async fn set_validity(
        &self,
        scope: Scope,
        author_id: Uuid,
        contact_id: Uuid,
        version: i64,
        invalid_reason: Option<String>,
        audit: ReferralAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        hold(&mut tx, scope, contact_id, None).await?;
        let current = lock_version(&mut tx, scope, contact_id, version).await?;
        if current.is_invalid == invalid_reason.is_some() {
            return Err(changed_meanwhile());
        }
        let step = match invalid_reason {
            Some(_) => ReferralStep::Invalidated,
            None => ReferralStep::Validated,
        };
        sqlx::query(
            "UPDATE customers.referrals SET invalid_reason = $3, \
             invalidated_at = CASE WHEN $3::text IS NOT NULL THEN $4 END, version = version + 1, \
             has_other_author = has_other_author OR recorded_by_user_id <> $5 \
             WHERE workspace_id = $1 AND contact_id = $2",
        )
        .bind(scope.workspace_id())
        .bind(contact_id)
        .bind(invalid_reason)
        .bind(clock::now())
        .bind(author_id)
        .execute(&mut *tx)
        .await?;
        let change = ReferralChange {
            contact_id,
            step,
            previous_referrer_id: None,
            referrer_id: Some(current.referrer_id),
        };
        finish(tx, change, audit).await
    }

    async fn list_made(
        &self,
        scope: Scope,
        referrer_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<MadeReferral>, MadeReferralCounts), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        require_contact(&mut conn, scope, referrer_id).await?;
        let (state, made) = (state(4), made_by("$2", 3));
        let (sent, succeeded): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT count(*), count(*) FILTER (WHERE state = 'succeeded') FROM (SELECT {state} AS state {made}) mine"
        )))
        .bind(scope.workspace_id())
        .bind(referrer_id)
        .bind(scope.only_member())
        .bind(scope.only_user())
        .fetch_one(&mut *conn)
        .await?;
        let rows: Vec<(Uuid, String, OffsetDateTime, String)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT referred.id, referred.name, r.recorded_at, {state} {made} \
                 ORDER BY r.recorded_at DESC, referred.id LIMIT $5 OFFSET $6"
            )))
            .bind(scope.workspace_id())
            .bind(referrer_id)
            .bind(scope.only_member())
            .bind(scope.only_user())
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        let made = rows
            .into_iter()
            .map(|(contact_id, name, recorded_at, state)| {
                Ok(MadeReferral {
                    contact_id,
                    name,
                    recorded_at,
                    state: parse_state(&state)?,
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        let counts = MadeReferralCounts {
            sent: sent.unsigned_abs(),
            succeeded: succeeded.unsigned_abs(),
        };
        Ok((made, counts))
    }
}
