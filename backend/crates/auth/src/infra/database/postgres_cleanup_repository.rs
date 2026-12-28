use std::collections::HashSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::CleanupRepository;
use crate::enterprise::entities::StoredFile;

pub struct PostgresCleanupRepository {
    pool: PgPool,
}

impl PostgresCleanupRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CleanupRepository for PostgresCleanupRepository {
    async fn delete_rate_limits(
        &self,
        last_hit_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "DELETE FROM auth.rate_limits WHERE (scope, subject_hash) IN \
             (SELECT scope, subject_hash FROM auth.rate_limits \
             WHERE NOT EXISTS (SELECT 1 FROM unnest(hits) AS hit WHERE hit >= $1) \
             FOR UPDATE SKIP LOCKED)",
        )
        .bind(last_hit_before)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delete_sessions(&self, over_before: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM auth.sessions WHERE ended_at < $1 OR last_used_at < $1 \
             FOR UPDATE SKIP LOCKED",
        )
        .bind(over_before)
        .fetch_all(&mut *tx)
        .await?;
        for statement in [
            "DELETE FROM auth.push_devices WHERE session_id = ANY ($1)",
            "DELETE FROM auth.refresh_tokens WHERE session_id = ANY ($1)",
            "DELETE FROM auth.sessions WHERE id = ANY ($1)",
        ] {
            sqlx::query(statement).bind(&ids).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn delete_recovery_links(&self, expired_at: OffsetDateTime) -> Result<(), UseCaseError> {
        // The former table has no use anymore, and a later version may drop it.
        let has_former: bool =
            sqlx::query_scalar("SELECT to_regclass('auth.password_recoveries') IS NOT NULL")
                .fetch_one(&self.pool)
                .await?;
        let former =
            has_former.then_some("DELETE FROM auth.password_recoveries WHERE expires_at <= $1");
        let current = "DELETE FROM auth.recovery_links WHERE expires_at <= $1";
        for statement in [Some(current), former].into_iter().flatten() {
            sqlx::query(statement)
                .bind(expired_at)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    async fn delete_contact_changes(
        &self,
        created_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM auth.contact_changes WHERE created_at < $1")
            .bind(created_before)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete_previous_emails(
        &self,
        replaced_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM auth.previous_emails WHERE replaced_at < $1")
            .bind(replaced_before)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete_person_events(
        &self,
        occurred_before: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM auth.person_events WHERE occurred_at < $1")
            .bind(occurred_before)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar("SELECT id FROM auth.workspaces")
            .fetch_all(&self.pool)
            .await?)
    }

    async fn profile_files_in_use(&self) -> Result<HashSet<StoredFile>, UseCaseError> {
        let files: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT photo_workspace_id, photo_key FROM auth.broker_profiles WHERE photo_key IS NOT NULL \
             UNION ALL \
             SELECT creci_card_workspace_id, creci_card_key FROM auth.broker_profiles WHERE creci_card_key IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(files
            .into_iter()
            .map(|(workspace_id, key)| StoredFile { workspace_id, key })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;
    use crate::enterprise::entities::PREVIOUS_EMAIL_LIFETIME;
    use crate::test_support::{insert_user, insert_workspace, person_events};

    async fn left(pool: &PgPool, sql: &'static str) -> Vec<String> {
        sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
    }

    async fn execute(pool: &PgPool, sql: &'static str, id: Uuid) {
        sqlx::query(sql).bind(id).execute(pool).await.unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_limits_without_a_recent_hit_are_deleted(pool: PgPool) {
        sqlx::query(
            "INSERT INTO auth.rate_limits (scope, subject_hash, hits) VALUES \
             ('old', 'a', ARRAY[now() - interval '5 days', now() - interval '49 hours']), \
             ('empty', 'a', '{}'), \
             ('recent', 'a', ARRAY[now() - interval '5 days', now() - interval '47 hours'])",
        )
        .execute(&pool)
        .await
        .unwrap();

        PostgresCleanupRepository::new(pool.clone())
            .delete_rate_limits(clock::now() - Duration::days(2))
            .await
            .unwrap();

        let kept = left(&pool, "SELECT scope FROM auth.rate_limits").await;
        assert_eq!(kept, ["recent"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn replaced_tokens_of_a_live_session_stay_however_old_they_are(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        for (device, last_used, ended) in [
            ("live", "1 day", None),
            ("just ended", "31 days", Some("29 days")),
            ("ended", "40 days", Some("31 days")),
            ("idle", "31 days", None),
        ] {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO auth.sessions (id, user_id, device, mobile, created_at, last_used_at, ended_at) \
                 VALUES ($1, $2, $3, false, now() - interval '80 days', now() - $4::interval, now() - $5::interval)",
            )
            .bind(id)
            .bind(ana)
            .bind(device)
            .bind(last_used)
            .bind(ended)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO auth.refresh_tokens (token_hash, session_id, created_at, replaced_at) VALUES \
                 ($2 || ' replaced', $1, now() - interval '80 days', now() - interval '79 days'), \
                 ($2 || ' current', $1, now(), NULL)",
            )
            .bind(id)
            .bind(device)
            .execute(&pool)
            .await
            .unwrap();
        }

        PostgresCleanupRepository::new(pool.clone())
            .delete_sessions(clock::now() - Duration::days(30))
            .await
            .unwrap();

        let tokens = "SELECT token_hash FROM auth.refresh_tokens ORDER BY token_hash";
        assert_eq!(left(&pool, tokens).await, ["live current", "live replaced"]);
        let sessions = "SELECT device FROM auth.sessions";
        assert_eq!(left(&pool, sessions).await, ["live"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_expired_recovery_links_are_deleted_with_or_without_the_former_table(
        pool: PgPool,
    ) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let add = async |table: &str, user: Uuid, link: &str, expires_in: &str| {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO auth.{table} (user_id, token_hash, email_normalized, created_at, expires_at) \
                 VALUES ($1, $2, 'a@example.com', now() - interval '90 minutes', now() + $3::interval)"
            )))
            .bind(user)
            .bind(link)
            .bind(expires_in)
            .execute(&pool)
            .await
            .unwrap();
        };
        add("recovery_links", ana, "expired", "-1 second").await;
        add("recovery_links", ana, "valid", "1 minute").await;
        add("password_recoveries", ana, "former expired", "-1 second").await;
        add("password_recoveries", bia, "former valid", "1 minute").await;
        let repository = PostgresCleanupRepository::new(pool.clone());

        repository
            .delete_recovery_links(clock::now())
            .await
            .unwrap();
        let links = "SELECT token_hash FROM auth.recovery_links";
        assert_eq!(left(&pool, links).await, ["valid"]);
        let former = "SELECT token_hash FROM auth.password_recoveries";
        assert_eq!(left(&pool, former).await, ["former valid"]);

        sqlx::query("DROP TABLE auth.password_recoveries")
            .execute(&pool)
            .await
            .unwrap();
        add("recovery_links", bia, "expired later", "-1 second").await;
        repository
            .delete_recovery_links(clock::now())
            .await
            .unwrap();
        assert_eq!(left(&pool, links).await, ["valid"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_abandoned_contact_changes_are_deleted(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        execute(
            &pool,
            "INSERT INTO auth.contact_changes (user_id, channel, session_id, address, address_normalized, created_at) VALUES \
             ($1, 'email', $1, 'a@example.com', 'a@example.com', now() - interval '25 hours'), \
             ($1, 'phone', $1, '+5562900000009', '+5562900000009', now() - interval '23 hours')",
            ana,
        )
        .await;

        PostgresCleanupRepository::new(pool.clone())
            .delete_contact_changes(clock::now() - Duration::DAY)
            .await
            .unwrap();

        let kept = left(&pool, "SELECT channel FROM auth.contact_changes").await;
        assert_eq!(kept, ["phone"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_previous_email_is_kept_only_while_it_still_gets_the_notice(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        execute(
            &pool,
            "INSERT INTO auth.previous_emails (user_id, email, replaced_at) VALUES \
             ($1, 'old@example.com', now() - interval '169 hours'), \
             ($1, 'recent@example.com', now() - interval '167 hours')",
            ana,
        )
        .await;

        PostgresCleanupRepository::new(pool.clone())
            .delete_previous_emails(clock::now() - PREVIOUS_EMAIL_LIFETIME)
            .await
            .unwrap();

        let kept = left(&pool, "SELECT email FROM auth.previous_emails").await;
        assert_eq!(kept, ["recent@example.com"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_event_outlives_its_session_and_leaves_only_by_its_own_age(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        execute(
            &pool,
            "INSERT INTO auth.sessions (id, user_id, mobile, created_at, last_used_at) \
             VALUES ($1, $1, false, now() - interval '80 days', now() - interval '31 days')",
            ana,
        )
        .await;
        execute(
            &pool,
            "INSERT INTO auth.person_events (id, user_id, event, session_id, channel, occurred_at) VALUES \
             (gen_random_uuid(), $1, 'session_started', $1, 'web', now() - interval '80 days'), \
             (gen_random_uuid(), $1, 'two_factor_disabled', $1, 'web', now() - interval '31 days')",
            ana,
        )
        .await;
        let repository = PostgresCleanupRepository::new(pool.clone());
        let sessions = "SELECT id::text FROM auth.sessions";

        let cutoff = clock::now() - Duration::days(30);
        repository.delete_sessions(cutoff).await.unwrap();
        assert!(left(&pool, sessions).await.is_empty());
        assert_eq!(
            person_events(&pool, ana).await,
            ["session_started", "two_factor_disabled"]
        );

        let cutoff = clock::now() - Duration::days(60);
        repository.delete_person_events(cutoff).await.unwrap();
        assert_eq!(person_events(&pool, ana).await, ["two_factor_disabled"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn both_files_of_a_profile_are_in_use_each_in_its_workspace(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let first = insert_workspace(&pool, "52998224725").await;
        let second = insert_workspace(&pool, "11144477735").await;
        execute(
            &pool,
            "INSERT INTO auth.broker_profiles (user_id, created_at, updated_at) VALUES ($1, now(), now())",
            ana,
        )
        .await;
        sqlx::query(
            "UPDATE auth.broker_profiles SET photo_workspace_id = $1, photo_key = 'photo', \
             creci_card_workspace_id = $2, creci_card_key = 'card'",
        )
        .bind(first)
        .bind(second)
        .execute(&pool)
        .await
        .unwrap();
        let repository = PostgresCleanupRepository::new(pool);

        let files = repository.profile_files_in_use().await.unwrap();

        let file = |workspace_id, key: &str| StoredFile {
            workspace_id,
            key: key.into(),
        };
        let expected = HashSet::from([file(first, "photo"), file(second, "card")]);
        assert!(files == expected);
        let mut ids = repository.workspace_ids().await.unwrap();
        ids.sort();
        assert_eq!(ids, [first, second]);
    }
}
