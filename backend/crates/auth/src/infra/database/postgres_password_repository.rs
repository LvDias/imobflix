use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use sqlx::{PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_notice_repository::insert_notice;
use super::postgres_person_event_repository::insert_person_event;
use crate::application::repositories::traits::{NewPassword, PasswordRepository};
use crate::enterprise::entities::{PasswordRecovery, PersonEvent};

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
    sqlx::query("DELETE FROM auth.recovery_links WHERE user_id = $1")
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
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM auth.recovery_links WHERE user_id = $1 AND expires_at <= $2")
            .bind(recovery.user_id())
            .bind(recovery.created_at())
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO auth.recovery_links (token_hash, user_id, email_normalized, created_at, expires_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(recovery.token_hash())
        .bind(recovery.user_id())
        .bind(recovery.email().normalized())
        .bind(recovery.created_at())
        .bind(recovery.expires_at())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn find_recovering_user(
        &self,
        token_hash: &str,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT r.user_id FROM auth.recovery_links r JOIN auth.users u ON u.id = r.user_id \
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
        // Stamped with the login held: an entry in the area of the team written while this waited is from before it.
        let event = PersonEvent {
            occurred_at: clock::now(),
            ..new.event.clone()
        };
        let new = NewPassword {
            event: &event,
            ..*new
        };
        replace_password(tx, &new, Some(kept_session_id)).await?;
        Ok(true)
    }

    async fn reset(&self, new: &NewPassword<'_>, token_hash: &str) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR UPDATE")
            .bind(new.user_id)
            .execute(&mut *tx)
            .await?;
        let recovery = sqlx::query(
            "SELECT 1 FROM auth.recovery_links r JOIN auth.users u ON u.id = r.user_id \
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
    use super::*;
    use crate::application::repositories::traits::UserRepository;
    use crate::enterprise::entities::{Notice, NoticeKind};
    use crate::infra::database::PostgresUserRepository;
    use crate::test_support::{insert_user, person_event, wait_for_a_blocked_query};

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
    async fn a_change_that_waited_is_stamped_when_it_happens_and_changes_the_same(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let kept = Uuid::now_v7();
        for session in [kept, Uuid::now_v7()] {
            sqlx::query(
                "INSERT INTO auth.sessions (id, user_id, mobile, created_at, last_used_at) \
                 VALUES ($1, $2, false, now(), now())",
            )
            .bind(session)
            .bind(ana)
            .execute(&pool)
            .await
            .unwrap();
        }
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR SHARE")
            .bind(ana)
            .execute(&mut *held)
            .await
            .unwrap();
        let notice = notice(ana);
        let changing = tokio::spawn({
            let repository = PostgresPasswordRepository::new(pool.clone());
            let (notice, event) = (notice.clone(), person_event(ana));
            async move {
                let new = new_password(&notice, &event);
                repository.change(&new, "fake:senhalonga1!", kept).await
            }
        });
        wait_for_a_blocked_query(&pool).await;
        let meanwhile = clock::now();
        held.commit().await.unwrap();
        assert!(changing.await.unwrap().unwrap());

        let events: Vec<OffsetDateTime> =
            sqlx::query_scalar("SELECT occurred_at FROM auth.person_events WHERE user_id = $1")
                .bind(ana)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(matches!(events[..], [at] if at >= meanwhile));
        assert_eq!(hashes(&pool).await, ["new"]);
        let open: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM auth.sessions WHERE ended_at IS NULL")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(open, [kept]);
        let told: Vec<OffsetDateTime> = sqlx::query_scalar("SELECT occurred_at FROM auth.notices")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(told, [notice.occurred_at]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_link_works_until_one_is_used(pool: PgPool) {
        let repository = PostgresPasswordRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let links = ["1", "2", "3", "4", "5", "6", "7"];
        for hash in links {
            let recovery = recovery(&pool, ana, hash).await;
            repository.save_recovery(&recovery).await.unwrap();
        }
        let working = async || {
            let mut working = Vec::new();
            for hash in links {
                let found = repository.find_recovering_user(hash, clock::now()).await;
                working.extend(found.unwrap().map(|_| hash));
            }
            working
        };
        assert_eq!(working().await, links);

        let notice = notice(ana);
        let event = person_event(ana);
        let new = new_password(&notice, &event);
        assert!(repository.reset(&new, "1").await.unwrap());
        assert!(working().await.is_empty());

        for hash in links {
            let recovery = recovery(&pool, ana, hash).await;
            repository.save_recovery(&recovery).await.unwrap();
        }
        let notice = self::notice(ana);
        let event = person_event(ana);
        let new = new_password(&notice, &event);
        let changed = repository.change(&new, "new", Uuid::now_v7()).await;
        assert!(changed.unwrap());
        assert!(working().await.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_new_link_takes_the_expired_ones_of_its_person_out(pool: PgPool) {
        let repository = PostgresPasswordRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        for (user_id, hash) in [(ana, "old"), (bia, "of bia")] {
            let recovery = recovery(&pool, user_id, hash).await;
            repository.save_recovery(&recovery).await.unwrap();
        }
        sqlx::query("UPDATE auth.recovery_links SET expires_at = now() - interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();

        let recovery = recovery(&pool, ana, "new").await;
        repository.save_recovery(&recovery).await.unwrap();

        let kept: Vec<String> =
            sqlx::query_scalar("SELECT token_hash FROM auth.recovery_links ORDER BY token_hash")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(kept, ["new", "of bia"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_link_dies_with_a_new_email_or_a_deleted_user(pool: PgPool) {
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
        assert_eq!(find("first").await, Some(ana));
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
