use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{ClaimedNotice, NoticeRepository};
use crate::enterprise::entities::{Notice, NoticeKind};

pub struct PostgresNoticeRepository {
    pool: PgPool,
}

impl PostgresNoticeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct NoticeRow {
    id: Uuid,
    user_id: Uuid,
    kind: String,
    recipient: String,
    occurred_at: OffsetDateTime,
    attempts: i32,
    signs_in: bool,
}

pub(super) async fn insert_notice(
    conn: &mut PgConnection,
    notice: &Notice,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO auth.notices (id, user_id, kind, recipient, occurred_at, next_attempt_at) \
         VALUES ($1, $2, $3, $4, $5, $5)",
    )
    .bind(notice.id)
    .bind(notice.user_id)
    .bind(notice.kind.as_str())
    .bind(&notice.recipient)
    .bind(notice.occurred_at)
    .execute(conn)
    .await?;
    Ok(())
}

#[async_trait]
impl NoticeRepository for PostgresNoticeRepository {
    async fn save(&self, notice: &Notice) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        insert_notice(&mut conn, notice).await
    }

    async fn claim_due(&self, now: OffsetDateTime) -> Result<Option<ClaimedNotice>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let row: Option<NoticeRow> = sqlx::query_as(
            "UPDATE auth.notices SET attempts = attempts + 1 WHERE id = \
             (SELECT id FROM auth.notices WHERE next_attempt_at <= $1 \
             ORDER BY next_attempt_at, id LIMIT 1 FOR UPDATE SKIP LOCKED) \
             RETURNING id, user_id, kind, recipient, occurred_at, attempts, \
             EXISTS (SELECT 1 FROM auth.users u \
                 WHERE u.id = user_id AND lower(u.email) = lower(recipient)) AS signs_in",
        )
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        sqlx::query("UPDATE auth.notices SET next_attempt_at = $2 WHERE id = $1")
            .bind(row.id)
            .bind(now + Notice::retry_delay(row.attempts))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(ClaimedNotice {
            attempts: row.attempts,
            signs_in: row.signs_in,
            notice: Notice {
                id: row.id,
                user_id: row.user_id,
                kind: NoticeKind::parse(&row.kind)?,
                recipient: row.recipient,
                occurred_at: row.occurred_at,
            },
        }))
    }

    async fn delete(&self, id: Uuid) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM auth.notices WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;
    use crate::application::repositories::traits::UserRepository;
    use crate::infra::database::PostgresUserRepository;
    use crate::test_support::insert_user;

    #[sqlx::test(migrations = "./migrations")]
    async fn a_claimed_notice_is_hidden_until_its_retry_and_belongs_to_its_user(pool: PgPool) {
        let repository = PostgresNoticeRepository::new(pool.clone());
        let users = PostgresUserRepository::new(pool.clone());
        let now = clock::now();
        let mut saved = Vec::new();
        for (email, phone, kind) in [
            (
                "ana@example.com",
                "62900000001",
                NoticeKind::PasswordChanged,
            ),
            ("bia@example.com", "62900000002", NoticeKind::EmailChanged),
        ] {
            let id = insert_user(&pool, email, phone).await;
            let user = users.find_by_id(id).await.unwrap().unwrap();
            let notice = Notice::new(&user, kind, now);
            repository.save(&notice).await.unwrap();
            saved.push(notice);
        }

        for expected in &saved {
            let claimed = repository.claim_due(now).await.unwrap().unwrap();
            assert!(claimed.notice == *expected);
            assert_eq!(claimed.attempts, 1);
        }
        assert!(repository.claim_due(now).await.unwrap().is_none());

        repository.delete(saved[0].id).await.unwrap();
        let later = now + Duration::MINUTE;
        let again = repository.claim_due(later).await.unwrap().unwrap();
        assert!(again.notice == saved[1]);
        assert_eq!(again.attempts, 2);
        assert!(repository.claim_due(later).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn two_workers_never_claim_the_same_notice(pool: PgPool) {
        let id = insert_user(&pool, "ana@example.com", "62900000001").await;
        let users = PostgresUserRepository::new(pool.clone());
        let user = users.find_by_id(id).await.unwrap().unwrap();
        let now = clock::now();
        let repository = PostgresNoticeRepository::new(pool);
        for _ in 0..2 {
            let notice = Notice::new(&user, NoticeKind::PhoneChanged, now);
            repository.save(&notice).await.unwrap();
        }

        let (first, second, third) = tokio::join!(
            repository.claim_due(now),
            repository.claim_due(now),
            repository.claim_due(now)
        );

        let claimed: std::collections::HashSet<Uuid> = [first, second, third]
            .into_iter()
            .filter_map(|claimed| claimed.unwrap())
            .map(|claimed| claimed.notice.id)
            .collect();
        assert_eq!(claimed.len(), 2);
    }
}
