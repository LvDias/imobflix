use shared_kernel::{UseCaseError, clock};
use time::{Duration, OffsetDateTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitWindow {
    Rolling(Duration),
    BusinessDay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimit {
    pub scope: &'static str,
    pub max: usize,
    pub window: LimitWindow,
}

impl RateLimit {
    pub const fn rolling(scope: &'static str, max: usize, window: Duration) -> Self {
        Self {
            scope,
            max,
            window: LimitWindow::Rolling(window),
        }
    }

    pub const fn daily(scope: &'static str, max: usize) -> Self {
        Self {
            scope,
            max,
            window: LimitWindow::BusinessDay,
        }
    }

    pub fn admit(
        &self,
        hits: &[OffsetDateTime],
        now: OffsetDateTime,
    ) -> Result<Vec<OffsetDateTime>, UseCaseError> {
        let mut live: Vec<OffsetDateTime> = hits
            .iter()
            .copied()
            .filter(|hit| self.expires_at(*hit) > now)
            .collect();
        live.sort();
        if live.len() < self.max {
            live.push(now);
            return Ok(live);
        }
        let retry_after = live
            .get(live.len() - self.max)
            .map_or(Duration::ZERO, |hit| self.expires_at(*hit) - now);
        Err(match self.window {
            LimitWindow::Rolling(_) => UseCaseError::RateLimited { retry_after },
            LimitWindow::BusinessDay => UseCaseError::DailyLimitReached { retry_after },
        })
    }

    pub fn expires_at(&self, hit: OffsetDateTime) -> OffsetDateTime {
        match self.window {
            LimitWindow::Rolling(window) => hit + window,
            LimitWindow::BusinessDay => clock::next_business_day_start(hit),
        }
    }
}

pub fn longest_wait(refusals: Vec<UseCaseError>) -> Result<(), UseCaseError> {
    refusals
        .into_iter()
        .max_by_key(UseCaseError::retry_after_seconds)
        .map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn rolling_window_frees_one_slot_when_the_oldest_hit_expires() {
        let limit = RateLimit::rolling("test", 2, Duration::minutes(15));
        let start = datetime!(2026-12-21 12:00 UTC);
        let hits = limit.admit(&[], start).unwrap();
        let hits = limit.admit(&hits, start + Duration::minutes(10)).unwrap();

        let refused = limit
            .admit(&hits, start + Duration::minutes(14))
            .unwrap_err();
        let hits = limit.admit(&hits, start + Duration::minutes(15)).unwrap();

        assert!(matches!(
            refused,
            UseCaseError::RateLimited { retry_after } if retry_after == Duration::MINUTE
        ));
        assert_eq!(hits.len(), 2);
        assert!(limit.admit(&hits, start + Duration::minutes(16)).is_err());
    }

    #[test]
    fn daily_limit_resets_at_midnight_in_sao_paulo() {
        let limit = RateLimit::daily("test", 1);
        let hits = limit.admit(&[], datetime!(2026-12-21 12:00 UTC)).unwrap();

        let refused = limit
            .admit(&hits, datetime!(2026-12-22 02:59 UTC))
            .unwrap_err();

        assert!(matches!(
            refused,
            UseCaseError::DailyLimitReached { retry_after } if retry_after == Duration::MINUTE
        ));
        assert!(limit.admit(&hits, datetime!(2026-12-22 03:00 UTC)).is_ok());
    }

    #[test]
    fn a_limit_lowered_in_configuration_waits_for_enough_hits_to_expire() {
        let start = datetime!(2026-12-21 12:00 UTC);
        let hits = [
            start,
            start + Duration::MINUTE,
            start + Duration::minutes(2),
        ];

        let refused = RateLimit::rolling("test", 2, Duration::minutes(10))
            .admit(&hits, start + Duration::minutes(3))
            .unwrap_err();
        let blocked = RateLimit::rolling("test", 0, Duration::minutes(10)).admit(&hits, start);

        assert_eq!(refused.retry_after_seconds(), Some(8 * 60));
        assert!(blocked.is_err());
    }
}
