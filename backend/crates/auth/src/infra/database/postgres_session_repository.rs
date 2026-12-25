use async_trait::async_trait;
use shared_kernel::{PageRequest, SignedInUser, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_person_event_repository::insert_person_event;
use crate::application::repositories::traits::{Rotation, SessionRepository};
use crate::enterprise::entities::{
    ActiveAccount, Member, MemberData, PersonEvent, RefreshTokenState, Session,
};
use crate::enterprise::value_objects::{Device, Role};
use crate::infra::database::workspace_kind;

pub struct PostgresSessionRepository {
    pool: PgPool,
}

impl PostgresSessionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    id: Uuid,
    user_id: Uuid,
    device: Option<String>,
    mobile: bool,
    last_used_at: OffsetDateTime,
}

impl From<SessionRow> for Session {
    fn from(row: SessionRow) -> Self {
        Session::restore(
            row.id,
            row.user_id,
            Device {
                name: row.device,
                mobile: row.mobile,
            },
            row.last_used_at,
        )
    }
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    active_workspace_id: Option<Uuid>,
    member_id: Option<Uuid>,
    workspace_id: Option<Uuid>,
    kind: Option<String>,
    role: Option<String>,
    finance_granted: Option<bool>,
    is_suspended: bool,
}

impl AccountRow {
    fn member(self, user_id: Uuid) -> Option<Result<Member, UseCaseError>> {
        let (id, workspace_id) = (self.member_id?, self.workspace_id?);
        let (kind, role) = (self.kind?, self.role?);
        let data = workspace_kind(&kind).and_then(|workspace_kind| {
            Ok(MemberData {
                workspace_id,
                workspace_kind,
                user_id,
                role: Role::parse(&role)?,
                finance_granted: self.finance_granted.unwrap_or_default(),
            })
        });
        Some(data.map(|data| Member::restore(id, data)))
    }
}

#[async_trait]
impl SessionRepository for PostgresSessionRepository {
    async fn start(
        &self,
        session: &Session,
        refresh_token_hash: &str,
        checked_password_hash: &str,
        event: &PersonEvent,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let user = sqlx::query(
            "SELECT 1 FROM auth.users WHERE id = $1 AND password_hash = $2 AND deleted_at IS NULL \
             AND email_verified_at IS NOT NULL AND phone_verified_at IS NOT NULL FOR SHARE",
        )
        .bind(session.user_id())
        .bind(checked_password_hash)
        .fetch_optional(&mut *tx)
        .await?;
        if user.is_none() {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, device, mobile, created_at, last_used_at) \
             VALUES ($1, $2, $3, $4, $5, $5)",
        )
        .bind(session.id())
        .bind(session.user_id())
        .bind(&session.device().name)
        .bind(session.device().mobile)
        .bind(session.last_used_at())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO auth.refresh_tokens (token_hash, session_id, created_at) VALUES ($1, $2, $3)",
        )
        .bind(refresh_token_hash)
        .bind(session.id())
        .bind(session.last_used_at())
        .execute(&mut *tx)
        .await?;
        insert_person_event(&mut tx, event).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn rotate(
        &self,
        presented_hash: &str,
        next_hash: &str,
        now: OffsetDateTime,
    ) -> Result<Rotation, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let session: Option<Session> = sqlx::query_as::<_, SessionRow>(
            "SELECT id, user_id, device, mobile, last_used_at FROM auth.sessions \
             WHERE id = (SELECT session_id FROM auth.refresh_tokens WHERE token_hash = $1) \
             AND ended_at IS NULL AND last_used_at > $2 AND created_at > $3 AND EXISTS \
             (SELECT 1 FROM auth.users u WHERE u.id = sessions.user_id AND u.deleted_at IS NULL) \
             FOR UPDATE",
        )
        .bind(presented_hash)
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .fetch_optional(&mut *tx)
        .await?
        .map(Session::from);
        let Some(session) = session else {
            return Ok(Rotation::Refused);
        };
        let replaced_at: Option<OffsetDateTime> =
            sqlx::query_scalar("SELECT replaced_at FROM auth.refresh_tokens WHERE token_hash = $1")
                .bind(presented_hash)
                .fetch_one(&mut *tx)
                .await?;
        match Session::refresh_token_state(replaced_at, now) {
            RefreshTokenState::JustReplaced => return Ok(Rotation::JustReplaced(session)),
            RefreshTokenState::Reused => return Ok(Rotation::Reused(session)),
            RefreshTokenState::Current => {}
        }
        sqlx::query("UPDATE auth.refresh_tokens SET replaced_at = $2 WHERE token_hash = $1")
            .bind(presented_hash)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO auth.refresh_tokens (token_hash, session_id, created_at) VALUES ($1, $2, $3)",
        )
        .bind(next_hash)
        .bind(session.id())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE auth.sessions SET last_used_at = $2 WHERE id = $1")
            .bind(session.id())
            .bind(now)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Rotation::Rotated(session))
    }

    async fn find_by_refresh_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<SignedInUser>, UseCaseError> {
        let found: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT s.user_id, s.id FROM auth.refresh_tokens t \
             JOIN auth.sessions s ON s.id = t.session_id WHERE t.token_hash = $1",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;
        Ok(found.map(|(user_id, session_id)| SignedInUser {
            user_id,
            session_id,
        }))
    }

    async fn active_account(
        &self,
        user: &SignedInUser,
        now: OffsetDateTime,
    ) -> Result<Option<ActiveAccount>, UseCaseError> {
        let rows = sqlx::query_as::<_, AccountRow>(
            "SELECT s.active_workspace_id, m.id AS member_id, m.workspace_id, m.kind, m.role, m.finance_granted, \
             w.suspended_at IS NOT NULL AS is_suspended \
             FROM auth.sessions s JOIN auth.users u ON u.id = s.user_id \
             LEFT JOIN (auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id AND w.deleted_at IS NULL) \
             ON m.user_id = s.user_id AND m.deleted_at IS NULL \
             WHERE s.user_id = $1 AND s.id = $2 AND s.ended_at IS NULL AND s.last_used_at > $3 \
             AND s.created_at > $4 AND u.deleted_at IS NULL",
        )
        .bind(user.user_id)
        .bind(user.session_id)
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .fetch_all(&self.pool)
        .await?;
        let Some(first) = rows.first() else {
            return Ok(None);
        };
        let recorded = first.active_workspace_id;
        let suspended: Vec<Uuid> = rows
            .iter()
            .filter(|row| row.is_suspended)
            .filter_map(|row| row.workspace_id)
            .collect();
        let members = rows
            .into_iter()
            .filter_map(|row| row.member(user.user_id))
            .collect::<Result<Vec<_>, _>>()?;
        let account = ActiveAccount::resolve(recorded, members.clone());
        let (None, ActiveAccount::Chosen(member)) = (recorded, &account) else {
            return Ok(Some(account.unless_suspended(&suspended)));
        };
        let recorded: Option<Uuid> = sqlx::query_scalar(
            "UPDATE auth.sessions SET active_workspace_id = coalesce(active_workspace_id, $3) \
             WHERE user_id = $1 AND id = $2 AND ended_at IS NULL RETURNING active_workspace_id",
        )
        .bind(user.user_id)
        .bind(user.session_id)
        .bind(member.workspace_id())
        .fetch_optional(&self.pool)
        .await?;
        Ok(recorded.map(|recorded| {
            ActiveAccount::resolve(Some(recorded), members).unless_suspended(&suspended)
        }))
    }

    async fn switch_workspace(
        &self,
        user: &SignedInUser,
        workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let switched = sqlx::query(
            "UPDATE auth.sessions SET active_workspace_id = $3 \
             WHERE user_id = $1 AND id = $2 AND ended_at IS NULL AND last_used_at > $4 AND created_at > $5 \
             AND EXISTS (SELECT 1 FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = $1 AND m.workspace_id = $3 AND m.deleted_at IS NULL AND w.deleted_at IS NULL)",
        )
        .bind(user.user_id)
        .bind(user.session_id)
        .bind(workspace_id)
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .execute(&self.pool)
        .await?;
        Ok(switched.rows_affected() > 0)
    }

    async fn list_active(
        &self,
        user_id: Uuid,
        current_id: Uuid,
        page: PageRequest,
        now: OffsetDateTime,
    ) -> Result<(Vec<Session>, u64), UseCaseError> {
        let rows = sqlx::query_as::<_, SessionRow>(
            "SELECT id, user_id, device, mobile, last_used_at FROM auth.sessions \
             WHERE user_id = $1 AND ended_at IS NULL AND last_used_at > $2 AND created_at > $3 \
             ORDER BY id = $4 DESC, last_used_at DESC, id LIMIT $5 OFFSET $6",
        )
        .bind(user_id)
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .bind(current_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.sessions \
             WHERE user_id = $1 AND ended_at IS NULL AND last_used_at > $2 AND created_at > $3",
        )
        .bind(user_id)
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .fetch_one(&self.pool)
        .await?;
        Ok((
            rows.into_iter().map(Session::from).collect(),
            total.unsigned_abs(),
        ))
    }

    async fn end(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
        event: &PersonEvent,
    ) -> Result<Option<Session>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let ended = sqlx::query_as::<_, SessionRow>(
            "UPDATE auth.sessions SET ended_at = $3 \
             WHERE user_id = $1 AND id = $2 AND ended_at IS NULL AND last_used_at > $4 AND created_at > $5 \
             RETURNING id, user_id, device, mobile, last_used_at",
        )
        .bind(user_id)
        .bind(id)
        .bind(now)
        .bind(Session::idle_cutoff(now))
        .bind(Session::start_cutoff(now))
        .fetch_optional(&mut *tx)
        .await?;
        if ended.is_some() {
            insert_person_event(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(ended.map(Session::from))
    }

    async fn end_all(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
        event: &PersonEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let ended = sqlx::query(
            "UPDATE auth.sessions SET ended_at = $2 WHERE user_id = $1 AND ended_at IS NULL",
        )
        .bind(user_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if ended.rows_affected() > 0 {
            insert_person_event(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::test_support::{insert_unverified_user, insert_user, person_event};

    async fn started(repository: &PostgresSessionRepository, user_id: Uuid, token: &str) -> Uuid {
        let session = Session::new(user_id, Device::default(), clock::now());
        assert!(
            repository
                .start(&session, token, "fake:senhalonga1!", &person_event(user_id))
                .await
                .unwrap()
        );
        session.id()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_session_starts_only_for_a_verified_user_whose_password_did_not_change(pool: PgPool) {
        let repository = PostgresSessionRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_unverified_user(&pool, "bia@example.com", "62900000002").await;

        for (user_id, password_hash) in [(ana, "fake:old"), (bia, "fake:senhalonga1!")] {
            let session = Session::new(user_id, Device::default(), clock::now());
            let started = repository
                .start(&session, "token", password_hash, &person_event(user_id))
                .await;
            assert!(!started.unwrap());
        }
        started(&repository, ana, "token").await;
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn sessions_are_isolated_by_user(pool: PgPool) {
        let repository = PostgresSessionRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let session_a = started(&repository, ana, "a").await;
        let session_b = started(&repository, bia, "b").await;
        let now = clock::now();

        let (listed, total) = repository
            .list_active(ana, session_b, PageRequest::default(), now)
            .await
            .unwrap();
        assert_eq!((listed[0].id(), total), (session_a, 1));
        let is_active = async |user_id, session_id| {
            let user = SignedInUser {
                user_id,
                session_id,
            };
            repository
                .active_account(&user, now)
                .await
                .unwrap()
                .is_some()
        };
        assert!(!is_active(ana, session_b).await);
        assert!(
            repository
                .end(ana, session_b, now, &person_event(ana))
                .await
                .unwrap()
                .is_none()
        );
        repository
            .end_all(ana, now, &person_event(ana))
            .await
            .unwrap();
        assert!(!is_active(ana, session_a).await);
        assert!(is_active(bia, session_b).await);
    }
}
