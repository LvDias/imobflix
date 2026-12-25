use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_notice_repository::insert_notice;
use super::postgres_person_event_repository::insert_person_event;
use crate::application::repositories::traits::{NewPassword, PasswordRepository};
use crate::enterprise::entities::PasswordRecovery;

pub struct PostgresPasswordRepository {
    pool: PgPool,
}

impl PostgresPasswordRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn replace_password(
    mut tx: Transaction<'_, Postgres>,
    new: &NewPassword<'_>,
    kept_session_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    sqlx::query("UPDATE auth.users SET password_hash = $2, updated_at = $3 WHERE id = $1")
        .bind(new.user_id)
        .bind(new.password_hash)
        .bind(new.now)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM auth.password_recoveries WHERE user_id = $1")
        .bind(new.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE auth.sessions SET ended_at = $2 \
         WHERE user_id = $1 AND ended_at IS NULL AND id IS DISTINCT FROM $3",
    )
    .bind(new.user_id)
    .bind(new.now)
    .bind(kept_session_id)
    .execute(&mut *tx)
    .await?;
    insert_person_event(&mut tx, new.event).await?;
    insert_notice(&mut tx, new.notice).await?;
    tx.commit().await?;
    Ok(())
}

#[async_trait]
impl PasswordRepository for PostgresPasswordRepository {
    async fn save_recovery(&self, recovery: &PasswordRecovery) -> Result<(), UseCaseError> {
        sqlx::query(
            "INSERT INTO auth.password_recoveries (user_id, email_normalized, token_hash, created_at, expires_at) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (user_id) DO UPDATE SET email_normalized = excluded.email_normalized, \
             token_hash = excluded.token_hash, created_at = excluded.created_at, expires_at = excluded.expires_at",
        )
        .bind(recovery.user_id())
        .bind(recovery.email().normalized())
        .bind(recovery.token_hash())
        .bind(recovery.created_at())
        .bind(recovery.expires_at())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find_recovering_user(
        &self,
        token_hash: &str,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT r.user_id FROM auth.password_recoveries r JOIN auth.users u ON u.id = r.user_id \
             WHERE r.token_hash = $1 AND r.expires_at > $2 AND u.deleted_at IS NULL \
             AND u.email_normalized = r.email_normalized AND u.email_verified_at IS NOT NULL",
        )
        .bind(token_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn change(
        &self,
        new: &NewPassword<'_>,
        checked_password_hash: &str,
        kept_session_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let user = sqlx::query(
            "SELECT 1 FROM auth.users WHERE id = $1 AND password_hash = $2 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(new.user_id)
        .bind(checked_password_hash)
        .fetch_optional(&mut *tx)
        .await?;
        if user.is_none() {
            return Ok(false);
        }
        replace_password(tx, new, Some(kept_session_id)).await?;
        Ok(true)
    }

    async fn reset(&self, new: &NewPassword<'_>, token_hash: &str) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR UPDATE")
            .bind(new.user_id)
            .execute(&mut *tx)
            .await?;
        let recovery = sqlx::query(
            "SELECT 1 FROM auth.password_recoveries r JOIN auth.users u ON u.id = r.user_id \
             WHERE r.user_id = $1 AND r.token_hash = $2 AND r.expires_at > $3 AND u.deleted_at IS NULL \
             AND u.email_normalized = r.email_normalized AND u.email_verified_at IS NOT NULL",
        )
        .bind(new.user_id)
        .bind(token_hash)
        .bind(new.now)
        .fetch_optional(&mut *tx)
        .await?;
        if recovery.is_none() {
            return Ok(false);
        }
        replace_password(tx, new, None).await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::application::repositories::traits::UserRepository;
    use crate::enterprise::entities::{Notice, NoticeKind, PersonEvent};
    use crate::infra::database::PostgresUserRepository;
    use crate::test_support::{insert_user, person_event};

    async fn recovery(pool: &PgPool, user_id: Uuid, token_hash: &str) -> PasswordRecovery {
        let user = PostgresUserRepository::new(pool.clone())
            .find_by_id(user_id)
            .await
            .unwrap()
            .unwrap();
        PasswordRecovery::new(&user, token_hash.into(), clock::now())
    }

    async fn hashes(pool: &PgPool) -> Vec<String> {
        sqlx::query_scalar("SELECT password_hash FROM auth.users ORDER BY email")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    fn notice(user_id: Uuid) -> Notice {
        Notice {
            id: Uuid::now_v7(),
            user_id,
            kind: NoticeKind::PasswordChanged,
            recipient: "ana@example.com".into(),
            occurred_at: clock::now(),
            departure: None,
        }
    }

    fn new_password<'a>(notice: &'a Notice, event: &'a PersonEvent) -> NewPassword<'a> {
        NewPassword {
            user_id: notice.user_id,
            password_hash: "new",
            event,
            notice,
            now: clock::now(),
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_password_is_replaced_only_for_its_own_user(pool: PgPool) {
        let repository = PostgresPasswordRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        for (user_id, hash) in [(ana, "ana"), (bia, "bia")] {
            let recovery = recovery(&pool, user_id, hash).await;
            repository.save_recovery(&recovery).await.unwrap();
        }

        assert!(
            !repository
                .reset(&new_password(&notice(ana), &person_event(ana)), "bia")
                .await
                .unwrap()
        );
        assert!(
            !repository
                .change(
                    &new_password(&notice(ana), &person_event(ana)),
                    "fake:old",
                    Uuid::now_v7()
                )
                .await
                .unwrap()
        );
        assert_eq!(hashes(&pool).await, ["fake:senhalonga1!"; 2]);

        assert!(
            repository
                .reset(&new_password(&notice(ana), &person_event(ana)), "ana")
                .await
                .unwrap()
        );
        assert_eq!(hashes(&pool).await, ["new", "fake:senhalonga1!"]);
        let still_open = repository.find_recovering_user("bia", clock::now()).await;
        assert_eq!(still_open.unwrap(), Some(bia));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_link_dies_with_a_new_request_a_new_email_or_a_deleted_user(pool: PgPool) {
        let repository = PostgresPasswordRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        for hash in ["first", "second"] {
            let recovery = recovery(&pool, ana, hash).await;
            repository.save_recovery(&recovery).await.unwrap();
        }
        let find = async |hash| {
            let found = repository.find_recovering_user(hash, clock::now()).await;
            found.unwrap()
        };
        assert_eq!(find("first").await, None);
        assert_eq!(find("second").await, Some(ana));

        for (broken, restored) in [
            (
                "UPDATE auth.users SET email_normalized = 'nova@example.com'",
                "UPDATE auth.users SET email_normalized = 'ana@example.com'",
            ),
            (
                "UPDATE auth.users SET deleted_at = now()",
                "UPDATE auth.users SET deleted_at = NULL",
            ),
        ] {
            sqlx::query(broken).execute(&pool).await.unwrap();
            assert_eq!(find("second").await, None, "{broken}");
            let reset = repository
                .reset(&new_password(&notice(ana), &person_event(ana)), "second")
                .await;
            assert!(!reset.unwrap(), "{broken}");
            sqlx::query(restored).execute(&pool).await.unwrap();
        }
        assert!(
            repository
                .reset(&new_password(&notice(ana), &person_event(ana)), "second")
                .await
                .unwrap()
        );
    }
}
