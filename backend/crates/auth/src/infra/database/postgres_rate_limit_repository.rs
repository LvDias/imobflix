use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;

use crate::application::repositories::traits::{LimitHit, RateLimitRepository};
use crate::enterprise::value_objects::longest_wait;

pub struct PostgresRateLimitRepository {
    pool: PgPool,
}

impl PostgresRateLimitRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn lock(
    conn: &mut PgConnection,
    hit: &LimitHit,
) -> Result<Vec<OffsetDateTime>, UseCaseError> {
    let stored = sqlx::query_scalar(
        "INSERT INTO auth.rate_limits (scope, subject_hash, hits) VALUES ($1, $2, '{}') \
         ON CONFLICT (scope, subject_hash) DO UPDATE SET hits = rate_limits.hits RETURNING hits",
    )
    .bind(hit.limit.scope)
    .bind(&hit.subject_hash)
    .fetch_one(conn)
    .await?;
    Ok(stored)
}

async fn keep(
    conn: &mut PgConnection,
    hit: &LimitHit,
    hits: Vec<OffsetDateTime>,
) -> Result<(), UseCaseError> {
    sqlx::query("UPDATE auth.rate_limits SET hits = $3 WHERE scope = $1 AND subject_hash = $2")
        .bind(hit.limit.scope)
        .bind(&hit.subject_hash)
        .bind(hits)
        .execute(conn)
        .await?;
    Ok(())
}

#[async_trait]
impl RateLimitRepository for PostgresRateLimitRepository {
    async fn admit_all(
        &self,
        hits: &[LimitHit],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let mut refusals = Vec::new();
        let mut is_last = false;
        for hit in hits {
            let stored = lock(&mut tx, hit).await?;
            match hit.limit.admit(&stored, now) {
                Ok(admitted) => {
                    is_last |= admitted.len() >= hit.limit.max;
                    keep(&mut tx, hit, admitted).await?;
                }
                Err(refusal) => refusals.push(refusal),
            }
        }
        longest_wait(refusals)?;
        tx.commit().await?;
        Ok(is_last)
    }

    async fn admit_new(
        &self,
        total: &LimitHit,
        marks: &[LimitHit],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // First, so that two requests of the same subject wait for each other here.
        let mut counted = lock(&mut tx, total).await?;
        for mark in marks {
            let stored = lock(&mut tx, mark).await?;
            if let Ok(admitted) = mark.limit.admit(&stored, now) {
                keep(&mut tx, mark, admitted).await?;
                counted = total.limit.admit(&counted, now)?;
            }
        }
        keep(&mut tx, total, counted).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn release_all(&self, hits: &[LimitHit], at: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        for hit in hits {
            sqlx::query(
                "UPDATE auth.rate_limits \
                 SET hits = hits[:array_position(hits, $3) - 1] || hits[array_position(hits, $3) + 1:] \
                 WHERE scope = $1 AND subject_hash = $2 AND $3 = ANY (hits)",
            )
            .bind(hit.limit.scope)
            .bind(&hit.subject_hash)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::clock;
    use time::Duration;
    use tokio::task::JoinSet;

    use super::*;
    use crate::application::ports::HashPurpose;
    use crate::application::rate_limiter::RateLimiter;
    use crate::enterprise::value_objects::RateLimit;
    use crate::test_support::secrets;

    const PER_EMAIL: RateLimit = RateLimit::rolling("per_email", 5, Duration::HOUR);
    const PER_IP: RateLimit = RateLimit::daily("per_ip", 30);

    fn limiter(pool: &PgPool) -> Arc<RateLimiter> {
        Arc::new(RateLimiter::new(
            Arc::new(PostgresRateLimitRepository::new(pool.clone())),
            secrets(),
        ))
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn twenty_simultaneous_attempts_never_exceed_the_limit(pool: PgPool) {
        let limiter = limiter(&pool);
        let mut attempts = JoinSet::new();
        for index in 0..20 {
            let limiter = limiter.clone();
            attempts.spawn(async move {
                let mut limits = [(PER_EMAIL, "ana@example.com"), (PER_IP, "192.0.2.1")];
                if index % 2 == 0 {
                    limits.reverse();
                }
                limiter.reserve(&limits, clock::now()).await.map(|_| ())
            });
        }
        let results = attempts.join_all().await;

        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 5);
        for refused in results.into_iter().filter_map(Result::err) {
            assert!(matches!(refused, UseCaseError::RateLimited { .. }));
        }
        let counted: Vec<i32> =
            sqlx::query_scalar("SELECT cardinality(hits) FROM auth.rate_limits")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(counted, vec![5, 5]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_refusal_rolls_back_every_limit_of_the_attempt(pool: PgPool) {
        let limiter = limiter(&pool);
        let now = clock::now();
        let one_per_day = RateLimit::daily("one_per_day", 1);
        let _ = limiter
            .reserve(&[(one_per_day, "192.0.2.1")], now)
            .await
            .unwrap();

        for _ in 0..3 {
            let refused = limiter
                .reserve(
                    &[(PER_EMAIL, "ana@example.com"), (one_per_day, "192.0.2.1")],
                    now,
                )
                .await;
            assert!(matches!(
                refused.err(),
                Some(UseCaseError::DailyLimitReached { .. })
            ));
        }

        let stored: Vec<(String, i32)> =
            sqlx::query_as("SELECT scope, cardinality(hits) FROM auth.rate_limits ORDER BY scope")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(stored, vec![("one_per_day".to_string(), 1)]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn release_gives_back_one_slot_even_between_equal_times(pool: PgPool) {
        let limiter = limiter(&pool);
        let now = clock::now();
        let limits = [(PER_EMAIL, "ana@example.com")];
        for _ in 0..4 {
            let _ = limiter.reserve(&limits, now).await.unwrap();
        }
        let last = limiter.reserve(&limits, now).await.unwrap();
        assert!(limiter.reserve(&limits, now).await.is_err());

        limiter.release(last).await.unwrap();

        assert!(limiter.reserve(&limits, now).await.is_ok());
        assert!(limiter.reserve(&limits, now).await.is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn subjects_are_stored_only_as_hashes(pool: PgPool) {
        let _ = limiter(&pool)
            .reserve(&[(PER_EMAIL, "ana@example.com")], clock::now())
            .await
            .unwrap();
        let stored: String = sqlx::query_scalar("SELECT subject_hash FROM auth.rate_limits")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            stored,
            secrets().hash(HashPurpose::Limit("per_email"), "ana@example.com")
        );
    }
}
