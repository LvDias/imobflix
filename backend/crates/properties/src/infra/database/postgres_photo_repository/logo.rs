use shared_kernel::{Actor, OutboxEvent, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::{LogoProgress, PhotoLogoChange};
use crate::enterprise::entities::PhotoLogo;
use crate::infra::database::ownership::open_account;
use crate::infra::database::photo_row::{COLUMNS, PhotoRow};
use crate::infra::database::write_door::WriteDoor;

/// The ready photos `w` that carry the logo of their account, and that a screen can show.
const CARRY_THE_LOGO: &str = "properties.photos w \
     LEFT JOIN properties.properties p ON p.workspace_id = w.workspace_id AND p.id = w.property_id \
     LEFT JOIN properties.developments d ON d.workspace_id = w.workspace_id AND d.id = w.development_id \
     WHERE w.status = 'ready' AND w.floor_plan_id IS NULL AND p.deleted_at IS NULL AND p.anonymized_at IS NULL \
     AND p.transferred_at IS NULL AND d.deleted_at IS NULL";

pub async fn find(pool: &PgPool, workspace_id: Uuid) -> Result<PhotoLogo, UseCaseError> {
    let found: Option<(i32, Option<String>)> = sqlx::query_as(
        "SELECT version, storage_key FROM properties.photo_logos WHERE workspace_id = $1",
    )
    .bind(workspace_id)
    .fetch_optional(pool)
    .await?;
    Ok(logo_of(found))
}

fn logo_of(row: Option<(i32, Option<String>)>) -> PhotoLogo {
    row.map(|(version, storage_key)| PhotoLogo {
        version,
        storage_key,
    })
    .unwrap_or_default()
}

/// A ready photo that shows another logo than the one of its account now. A new logo has all its tries. The conditions
/// come twice because another server may have taken the same photo meanwhile. Any account may be next, so that one with
/// thousands of photos does not hold the others.
pub async fn take_behind(pool: &PgPool) -> Result<Option<PhotoRow>, UseCaseError> {
    let taken = sqlx::query_as(AssertSqlSafe(format!(
        "WITH behind AS (SELECT w.id, l.version FROM properties.photo_logos l \
             CROSS JOIN LATERAL (SELECT w.* FROM {CARRY_THE_LOGO} AND w.workspace_id = l.workspace_id \
                 AND w.logo_ended < l.version AND (w.logo_started < l.version OR w.next_attempt_at <= now()) \
                 LIMIT 1) w \
             ORDER BY random() LIMIT 1) \
         UPDATE properties.photos ph SET logo_started = behind.version, \
         attempts = CASE WHEN ph.logo_started < behind.version THEN 1 ELSE ph.attempts + 1 END, \
         updated_at = CASE WHEN ph.logo_started < behind.version THEN now() ELSE ph.updated_at END, \
         next_attempt_at = now() + interval '5 minutes' \
         FROM behind WHERE ph.id = behind.id AND ph.logo_ended < behind.version \
         AND (ph.logo_started < behind.version OR ph.next_attempt_at <= now()) RETURNING {COLUMNS}"
    )));
    Ok(taken.fetch_optional(pool).await?)
}

pub async fn progress(
    pool: &PgPool,
    workspace_id: Uuid,
    logo_version: i32,
) -> Result<LogoProgress, UseCaseError> {
    let (total, waiting, failed): (i64, i64, i64) = sqlx::query_as(AssertSqlSafe(format!(
        "SELECT count(*), count(*) FILTER (WHERE w.logo_ended < $2), \
         count(*) FILTER (WHERE w.logo_ended >= $2 AND w.logo_version <> $2) \
         FROM {CARRY_THE_LOGO} AND w.workspace_id = $1"
    )))
    .bind(workspace_id)
    .bind(logo_version)
    .fetch_one(pool)
    .await?;
    Ok(LogoProgress {
        total,
        waiting,
        failed,
    })
}

/// No photo is written here: each one finds out that it is behind.
pub async fn change(
    door: &WriteDoor,
    actor: &Actor,
    change: &PhotoLogoChange,
    audit: OutboxEvent,
) -> Result<Option<String>, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let mut tx = door.open(actor).await?;
    // The cleanup only looks at an account with a counter, also after the logo is erased.
    open_account(&mut tx, workspace_id).await?;
    let held: Option<(i32, Option<String>)> = sqlx::query_as(
        "SELECT version, storage_key FROM properties.photo_logos WHERE workspace_id = $1 FOR UPDATE",
    )
    .bind(workspace_id)
    .fetch_optional(&mut *tx)
    .await?;
    let held = logo_of(held);
    if held.version != change.version {
        return Err(UseCaseError::Conflict("photo_logo".into()));
    }
    if held.storage_key.is_none() && change.storage_key.is_none() {
        return Ok(None);
    }
    // Two first ones at once: the second waits for the first, and finds another version.
    let written = sqlx::query(
        "INSERT INTO properties.photo_logos AS l (workspace_id, version, storage_key, updated_at) \
         VALUES ($1, 1, $2, now()) ON CONFLICT (workspace_id) DO UPDATE SET version = l.version + 1, \
         storage_key = excluded.storage_key, updated_at = now() WHERE l.version = $3",
    )
    .bind(workspace_id)
    .bind(&change.storage_key)
    .bind(change.version)
    .execute(&mut *tx)
    .await?;
    if written.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("photo_logo".into()));
    }
    outbox::publish(&mut tx, &audit).await?;
    tx.commit().await?;
    Ok(held.storage_key)
}
