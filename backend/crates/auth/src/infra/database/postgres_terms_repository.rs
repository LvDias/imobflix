use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::TermsRepository;
use crate::enterprise::entities::TermsAcceptance;

pub struct PostgresTermsRepository {
    pool: PgPool,
}

impl PostgresTermsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct AcceptanceRow {
    version: String,
    accepted_at: OffsetDateTime,
}

impl From<AcceptanceRow> for TermsAcceptance {
    fn from(row: AcceptanceRow) -> Self {
        Self {
            version: row.version,
            accepted_at: row.accepted_at,
        }
    }
}

#[async_trait]
impl TermsRepository for PostgresTermsRepository {
    async fn accepted_versions(&self, user_id: Uuid) -> Result<Vec<String>, UseCaseError> {
        Ok(
            sqlx::query_scalar("SELECT version FROM auth.terms_acceptances WHERE user_id = $1")
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    async fn record(
        &self,
        user_id: Uuid,
        version: &str,
        now: OffsetDateTime,
    ) -> Result<TermsAcceptance, UseCaseError> {
        sqlx::query(
            "INSERT INTO auth.terms_acceptances (user_id, version, accepted_at) \
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(version)
        .bind(now)
        .execute(&self.pool)
        .await?;
        let row = sqlx::query_as::<_, AcceptanceRow>(
            "SELECT version, accepted_at FROM auth.terms_acceptances \
             WHERE user_id = $1 AND version = $2",
        )
        .bind(user_id)
        .bind(version)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }

    async fn seen_notices(&self, user_id: Uuid) -> Result<Vec<String>, UseCaseError> {
        Ok(
            sqlx::query_scalar("SELECT version FROM auth.terms_notices WHERE user_id = $1")
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    async fn record_seen_notice(
        &self,
        user_id: Uuid,
        version: &str,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "INSERT INTO auth.terms_notices (user_id, version, seen_at) VALUES ($1, $2, $3) \
             ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(version)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<TermsAcceptance>, u64), UseCaseError> {
        let total: i64 =
            sqlx::query_scalar("SELECT count(*) FROM auth.terms_acceptances WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await?;
        let rows = sqlx::query_as::<_, AcceptanceRow>(
            "SELECT version, accepted_at FROM auth.terms_acceptances WHERE user_id = $1 \
             ORDER BY accepted_at DESC, version DESC LIMIT $2 OFFSET $3",
        )
        .bind(user_id)
        .bind(i64::from(page.per_page))
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let accepted = rows.into_iter().map(Into::into).collect();
        Ok((accepted, u64::try_from(total).unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;
    use crate::test_support::insert_user;

    #[sqlx::test(migrations = "./migrations")]
    async fn accepting_twice_at_once_records_one_and_only_for_that_person(pool: PgPool) {
        let repository = PostgresTermsRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let now = clock::now();
        let later = now + Duration::minutes(1);

        let (one, other) = tokio::join!(
            repository.record(ana, "1.0", now),
            repository.record(ana, "1.0", later)
        );
        assert_eq!(one.unwrap(), other.unwrap());
        repository.record(ana, "1.1", later).await.unwrap();

        let page = PageRequest::default();
        let (accepted, total) = repository.list(ana, page).await.unwrap();
        assert_eq!(total, 2);
        assert_eq!(accepted.len(), 2);
        assert_eq!(repository.accepted_versions(ana).await.unwrap().len(), 2);
        assert!(repository.accepted_versions(bia).await.unwrap().is_empty());
        assert_eq!(repository.list(bia, page).await.unwrap().1, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_notice_is_seen_once_and_only_by_that_person(pool: PgPool) {
        let repository = PostgresTermsRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        for _ in 0..2 {
            let seen = repository.record_seen_notice(ana, "1.0", clock::now());
            seen.await.unwrap();
        }
        assert_eq!(repository.seen_notices(ana).await.unwrap(), ["1.0"]);
        assert!(repository.seen_notices(bia).await.unwrap().is_empty());
        assert!(repository.accepted_versions(ana).await.unwrap().is_empty());
    }
}
