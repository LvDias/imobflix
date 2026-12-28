use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::ports::{HashPurpose, Secrets};
use crate::application::repositories::traits::{LimitHit, RateLimitRepository};
use crate::enterprise::value_objects::RateLimit;

pub struct RateLimiter {
    repository: Arc<dyn RateLimitRepository>,
    secrets: Arc<dyn Secrets>,
}

#[must_use]
pub struct Reservation {
    hits: Vec<LimitHit>,
    at: OffsetDateTime,
    pub is_last: bool,
}

impl RateLimiter {
    pub fn new(repository: Arc<dyn RateLimitRepository>, secrets: Arc<dyn Secrets>) -> Self {
        Self {
            repository,
            secrets,
        }
    }

    pub async fn reserve(
        &self,
        limits: &[(RateLimit, &str)],
        now: OffsetDateTime,
    ) -> Result<Reservation, UseCaseError> {
        let mut hits: Vec<LimitHit> = limits
            .iter()
            .map(|(limit, subject)| self.hit(*limit, subject))
            .collect();
        hits.sort_by(|a, b| {
            (a.limit.scope, &a.subject_hash).cmp(&(b.limit.scope, &b.subject_hash))
        });
        let is_last = self.repository.admit_all(&hits, now).await?;
        Ok(Reservation {
            hits,
            at: now,
            is_last,
        })
    }

    /// Counts in `total` only the subjects of `marks` that `mark` still admits, all of them or none.
    pub async fn count_new(
        &self,
        (total, subject): (RateLimit, &str),
        (mark, marked): (RateLimit, &[String]),
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let marks: Vec<LimitHit> = marked.iter().map(|one| self.hit(mark, one)).collect();
        let total = self.hit(total, subject);
        self.repository.admit_new(&total, &marks, now).await
    }

    fn hit(&self, limit: RateLimit, subject: &str) -> LimitHit {
        LimitHit {
            limit,
            subject_hash: self.secrets.hash(HashPurpose::Limit(limit.scope), subject),
        }
    }

    pub async fn release(&self, reservation: Reservation) -> Result<(), UseCaseError> {
        self.repository
            .release_all(&reservation.hits, reservation.at)
            .await
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;
    use crate::application::repositories::fakes::InMemoryRateLimitRepository;
    use crate::test_support::secrets;

    const PER_EMAIL: RateLimit = RateLimit::rolling("per_email", 2, Duration::HOUR);
    const PER_IP: RateLimit = RateLimit::daily("per_ip", 1);

    fn limiter() -> RateLimiter {
        RateLimiter::new(Arc::new(InMemoryRateLimitRepository::default()), secrets())
    }

    #[tokio::test]
    async fn a_refusal_by_one_limit_uses_up_none_of_them() {
        let limiter = limiter();
        let now = clock::now();
        let _ = limiter.reserve(&[(PER_IP, "ip-1")], now).await.unwrap();

        for _ in 0..3 {
            let refused = limiter
                .reserve(&[(PER_EMAIL, "a@example.com"), (PER_IP, "ip-1")], now)
                .await;
            assert!(matches!(
                refused.err(),
                Some(UseCaseError::DailyLimitReached { .. })
            ));
        }

        for ip in ["ip-2", "ip-3"] {
            let admitted = limiter
                .reserve(&[(PER_EMAIL, "a@example.com"), (PER_IP, ip)], now)
                .await;
            assert!(admitted.is_ok());
        }
        assert!(
            limiter
                .reserve(&[(PER_EMAIL, "a@example.com")], now)
                .await
                .is_err()
        );
        assert!(
            limiter
                .reserve(&[(PER_EMAIL, "b@example.com")], now)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_released_reservation_does_not_count() {
        let limiter = limiter();
        let now = clock::now();
        for _ in 0..5 {
            let reservation = limiter.reserve(&[(PER_IP, "ip")], now).await.unwrap();
            limiter.release(reservation).await.unwrap();
        }
        assert!(limiter.reserve(&[(PER_IP, "ip")], now).await.is_ok());
    }

    #[tokio::test]
    async fn when_several_limits_refuse_the_longest_wait_is_reported() {
        let interval = RateLimit::rolling("interval", 1, Duration::SECOND);
        let window = RateLimit::rolling("window", 1, Duration::HOUR);
        let limiter = limiter();
        let now = clock::now();
        let limits = [(interval, "x"), (window, "x")];
        let _ = limiter.reserve(&limits, now).await.unwrap();

        let refused = limiter.reserve(&limits, now).await.err().unwrap();

        assert_eq!(refused.retry_after_seconds(), Some(3600));
    }
}
