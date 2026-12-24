use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::{Date, Duration, OffsetDateTime};

use crate::application::repositories::traits::SpendRepository;

/// Counted from the end of the month of the spend. The legal reading may still change it.
const LOGIN_KEPT_MONTHS: u32 = 12;

pub struct ForgetLoginsUseCase {
    spend_repository: Arc<dyn SpendRepository>,
}

impl ForgetLoginsUseCase {
    pub fn new(spend_repository: Arc<dyn SpendRepository>) -> Self {
        Self { spend_repository }
    }

    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let first_kept = first_kept(clock::business_date(now));
        self.spend_repository.forget_logins(first_kept).await
    }
}

fn first_kept(today: Date) -> Date {
    let first_of_month = |date: Date| date - Duration::days(i64::from(date.day()) - 1);
    (0..LOGIN_KEPT_MONTHS).fold(first_of_month(today), |month, _| {
        first_of_month(month - Duration::DAY)
    })
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;
    use crate::application::repositories::fakes::InMemorySpendRepository;

    #[tokio::test]
    async fn a_login_stays_for_12_whole_months_after_its_month_closed() {
        for (now, first_kept) in [
            (datetime!(2028-01-01 02:59 UTC), date!(2026 - 12 - 01)),
            (datetime!(2028-01-01 03:00 UTC), date!(2027 - 01 - 01)),
            (datetime!(2028-02-29 15:00 UTC), date!(2027 - 02 - 01)),
            (datetime!(2028-03-31 15:00 UTC), date!(2027 - 03 - 01)),
        ] {
            let repository = Arc::new(InMemorySpendRepository::default());
            let forget = ForgetLoginsUseCase::new(repository.clone());
            forget.handle(now).await.unwrap();
            let asked = *repository.logins_kept_from.lock().unwrap();
            assert_eq!(asked, Some(first_kept), "{now}");
        }
    }
}
