use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::workspace_kind;
use crate::application::repositories::traits::{PushDevice, PushDeviceRepository};
use crate::enterprise::entities::{Member, MemberData, Session};
use crate::enterprise::value_objects::Role;

pub struct PostgresPushDeviceRepository {
    pool: PgPool,
}

impl PostgresPushDeviceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct PushDeviceRow {
    session_id: Uuid,
    subscription: Vec<u8>,
    member_id: Uuid,
    workspace_id: Uuid,
    kind: String,
    user_id: Uuid,
    role: String,
    finance_granted: bool,
}

impl TryFrom<PushDeviceRow> for PushDevice {
    type Error = UseCaseError;

    fn try_from(row: PushDeviceRow) -> Result<Self, UseCaseError> {
        let data = MemberData {
            workspace_id: row.workspace_id,
            workspace_kind: workspace_kind(&row.kind)?,
            user_id: row.user_id,
            role: Role::parse(&row.role)?,
            finance_granted: row.finance_granted,
        };
        Ok(Self {
            session_id: row.session_id,
            subscription: row.subscription,
            member: Member::restore(row.member_id, data),
        })
    }
}

#[async_trait]
impl PushDeviceRepository for PostgresPushDeviceRepository {
    async fn exists(&self, session_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM auth.push_devices WHERE session_id = $1)",
        )
        .bind(session_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn save(
        &self,
        user: &SignedInUser,
        subscription: &[u8],
        endpoint_hash: &str,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM auth.push_devices WHERE session_id = $1 OR endpoint_hash = $2")
            .bind(user.session_id)
            .bind(endpoint_hash)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO auth.push_devices (session_id, subscription, endpoint_hash, created_at) \
             SELECT id, $3, $4, $5 FROM auth.sessions \
             WHERE id = $1 AND user_id = $2 AND ended_at IS NULL ON CONFLICT DO NOTHING",
        )
        .bind(user.session_id)
        .bind(user.user_id)
        .bind(subscription)
        .bind(endpoint_hash)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn delete(&self, session_id: Uuid) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM auth.push_devices WHERE session_id = $1")
            .bind(session_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete_of_ended_sessions(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        sqlx::query(
            "DELETE FROM auth.push_devices WHERE session_id IN (SELECT id FROM auth.sessions \
             WHERE ended_at IS NOT NULL OR last_used_at <= $1 OR created_at <= $2)",
        )
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list_live(&self, now: OffsetDateTime) -> Result<Vec<PushDevice>, UseCaseError> {
        sqlx::query_as::<_, PushDeviceRow>(
            "SELECT d.session_id, d.subscription, m.id AS member_id, m.workspace_id, m.kind, m.user_id, \
             m.role, m.finance_granted \
             FROM auth.push_devices d JOIN auth.sessions s ON s.id = d.session_id \
             JOIN auth.users u ON u.id = s.user_id \
             JOIN auth.members m ON m.user_id = s.user_id AND m.workspace_id = s.active_workspace_id \
             JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE s.ended_at IS NULL AND s.last_used_at > $1 AND s.created_at > $2 \
             AND u.deleted_at IS NULL AND m.deleted_at IS NULL AND w.deleted_at IS NULL \
             AND w.suspended_at IS NULL ORDER BY d.session_id",
        )
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn claim(
        &self,
        session_id: Uuid,
        hour: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        // The row is locked: another copy of the API waits here, and then finds the hour in the list.
        let claimed = sqlx::query(
            "UPDATE auth.push_devices \
             SET told = array_append(ARRAY(SELECT hour FROM unnest(told) AS hour WHERE hour > $3), $2) \
             WHERE session_id = $1 AND NOT ($2 = ANY (told))",
        )
        .bind(session_id)
        .bind(hour)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(claimed.rows_affected() > 0)
    }

    async fn release(&self, session_id: Uuid, hour: OffsetDateTime) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE auth.push_devices SET told = array_remove(told, $2) WHERE session_id = $1",
        )
        .bind(session_id)
        .bind(hour)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
