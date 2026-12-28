use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::departure::spend_identity;
use super::postgres_own_data_repository::tell_person;
use super::{lock_account, lock_person, unless_violates};
use crate::application::identity::ConfirmedIdentity;
use crate::application::repositories::traits::{AccountExportRepository, BuiltExport};
use crate::application::usecases::account_export::{gone, in_progress};
use crate::enterprise::entities::{AccountExport, AccountExportStatus, NoticeKind};

const COLUMNS: &str =
    "e.id, e.workspace_id, e.user_id, e.status, e.asked_at, e.started_at, e.expires_at";
const IS_HOLDER: &str = "EXISTS (SELECT 1 FROM auth.members m \
     JOIN auth.workspaces w ON w.id = m.workspace_id JOIN auth.users u ON u.id = m.user_id \
     WHERE m.workspace_id = e.workspace_id AND m.user_id = e.user_id AND m.role = 'owner' \
     AND m.deleted_at IS NULL AND w.kind = 'individual' AND w.suspended_at IS NULL \
     AND w.deleted_at IS NULL AND u.deleted_at IS NULL)";
const MOST_ATTEMPTS: i32 = 3;
/// Longer than an attempt may take: one older than this belongs to a process that stopped.
const ABANDONED: &str = "interval '20 minutes'";

pub struct PostgresAccountExportRepository {
    pool: PgPool,
}

impl PostgresAccountExportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ExportRow {
    id: Uuid,
    workspace_id: Uuid,
    user_id: Uuid,
    status: String,
    asked_at: OffsetDateTime,
    started_at: Option<OffsetDateTime>,
    expires_at: Option<OffsetDateTime>,
}

impl TryFrom<ExportRow> for AccountExport {
    type Error = UseCaseError;

    fn try_from(row: ExportRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            workspace_id: row.workspace_id,
            user_id: row.user_id,
            status: AccountExportStatus::parse(&row.status)?,
            asked_at: row.asked_at,
            started_at: row.started_at,
            expires_at: row.expires_at,
        })
    }
}

async fn is_holder(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    user_id: Uuid,
) -> Result<bool, UseCaseError> {
    let sql =
        format!("SELECT {IS_HOLDER} FROM (SELECT $1::uuid AS workspace_id, $2::uuid AS user_id) e");
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(user_id)
        .fetch_one(conn)
        .await?)
}

/// The person and the account stay as they are read here until the end of the transaction.
async fn lock_holder(conn: &mut PgConnection, export: &AccountExport) -> Result<(), UseCaseError> {
    lock_person(conn, export.user_id).await?;
    if !lock_account(conn, export.workspace_id).await? {
        return Err(UseCaseError::AccountSuspended);
    }
    match is_holder(conn, export.workspace_id, export.user_id).await? {
        true => Ok(()),
        false => Err(UseCaseError::Forbidden),
    }
}

#[async_trait]
impl AccountExportRepository for PostgresAccountExportRepository {
    async fn is_holder(&self, workspace_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        is_holder(&mut conn, workspace_id, user_id).await
    }

    async fn last(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<AccountExport>, UseCaseError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM auth.account_exports e WHERE e.workspace_id = $1 AND e.user_id = $2 \
             ORDER BY e.asked_at DESC, e.id DESC LIMIT 1"
        );
        sqlx::query_as::<_, ExportRow>(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn request(
        &self,
        export: &AccountExport,
        identity: &ConfirmedIdentity,
        audit: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        lock_holder(&mut tx, export).await?;
        let inserted = unless_violates(
            "account_exports_open_unique",
            sqlx::query(
                "INSERT INTO auth.account_exports (id, workspace_id, user_id, status, asked_at) \
                 VALUES ($1, $2, $3, 'waiting', $4)",
            )
            .bind(export.id)
            .bind(export.workspace_id)
            .bind(export.user_id)
            .bind(export.asked_at)
            .execute(&mut *tx)
            .await,
        )?;
        if !inserted {
            return Err(in_progress());
        }
        sqlx::query(
            "UPDATE auth.account_exports SET expires_at = $2 \
             WHERE workspace_id = $1 AND status = 'ready' AND expires_at > $2",
        )
        .bind(export.workspace_id)
        .bind(export.asked_at)
        .execute(&mut *tx)
        .await?;
        let kind = NoticeKind::AccountExportRequested;
        tell_person(&mut tx, &identity.user, kind, export.asked_at).await?;
        outbox::publish(&mut tx, audit).await?;
        spend_identity(&mut tx, identity, export.asked_at).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record_download(
        &self,
        export: &AccountExport,
        identity: &ConfirmedIdentity,
        audit: &OutboxEvent,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        lock_holder(&mut tx, export).await?;
        let is_there: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM auth.account_exports \
             WHERE workspace_id = $1 AND id = $2 AND status = 'ready' AND expires_at > $3)",
        )
        .bind(export.workspace_id)
        .bind(export.id)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        if !is_there {
            return Err(gone());
        }
        outbox::publish(&mut tx, audit).await?;
        spend_identity(&mut tx, identity, now).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn ready(&self, now: OffsetDateTime) -> Result<Vec<AccountExport>, UseCaseError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM auth.account_exports e WHERE e.status = 'ready' AND e.expires_at > $1"
        );
        sqlx::query_as::<_, ExportRow>(sqlx::AssertSqlSafe(sql))
            .bind(now)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(TryInto::try_into)
            .collect()
    }

    async fn end(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE auth.account_exports SET expires_at = $3 \
             WHERE workspace_id = $1 AND id = $2 AND status = 'ready'",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn claim(&self, now: OffsetDateTime) -> Result<Option<AccountExport>, UseCaseError> {
        let sql = format!(
            "UPDATE auth.account_exports AS e SET status = 'building', started_at = $1, attempts = e.attempts + 1 \
             WHERE e.id = (SELECT due.id FROM auth.account_exports AS due WHERE due.attempts < $2 \
             AND ((due.status = 'waiting' AND (due.started_at IS NULL OR due.started_at <= $1::timestamptz - interval '1 minute')) \
             OR (due.status = 'building' AND due.started_at <= $1::timestamptz - {ABANDONED})) \
             ORDER BY due.asked_at LIMIT 1 FOR UPDATE SKIP LOCKED) RETURNING {COLUMNS}"
        );
        sqlx::query_as::<_, ExportRow>(sqlx::AssertSqlSafe(sql))
            .bind(now)
            .bind(MOST_ATTEMPTS)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn finish(&self, export: &AccountExport, built: BuiltExport) -> Result<(), UseCaseError> {
        let (status, expires_at, left_out) = match built {
            BuiltExport::Ready {
                expires_at,
                left_out,
            } => ("ready", Some(expires_at), Some(left_out)),
            BuiltExport::TooLarge => ("too_large", None, None),
            BuiltExport::Failed => ("failed", None, None),
        };
        let sql = format!(
            "UPDATE auth.account_exports AS e SET \
             status = CASE WHEN $3 = 'failed' AND e.attempts < $6 THEN 'waiting' ELSE $3 END, \
             expires_at = $4, left_out = $5 \
             WHERE e.workspace_id = $7 AND e.id = $1 AND e.status = 'building' AND e.started_at = $2 AND ($3 <> 'ready' OR {IS_HOLDER})"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(export.id)
            .bind(export.started_at)
            .bind(status)
            .bind(expires_at)
            .bind(left_out)
            .bind(MOST_ATTEMPTS)
            .bind(export.workspace_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn next_to_remove(
        &self,
        now: OffsetDateTime,
        is_enabled: bool,
    ) -> Result<Option<AccountExport>, UseCaseError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM auth.account_exports e WHERE e.status IN ('waiting', 'building', 'ready') \
             AND (NOT $2 OR (e.status = 'ready' AND e.expires_at <= $1) \
             OR (e.status = 'building' AND e.attempts >= $3 AND e.started_at <= $1::timestamptz - {ABANDONED}) \
             OR NOT {IS_HOLDER}) ORDER BY e.asked_at LIMIT 1"
        );
        sqlx::query_as::<_, ExportRow>(sqlx::AssertSqlSafe(sql))
            .bind(now)
            .bind(is_enabled)
            .bind(MOST_ATTEMPTS)
            .fetch_optional(&self.pool)
            .await?
            .map(TryInto::try_into)
            .transpose()
    }

    async fn removed(&self, workspace_id: Uuid, id: Uuid) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE auth.account_exports SET status = CASE status WHEN 'ready' THEN 'removed' ELSE 'failed' END \
             WHERE workspace_id = $1 AND id = $2 AND status IN ('waiting', 'building', 'ready')",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
