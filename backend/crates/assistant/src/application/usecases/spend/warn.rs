use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::SpendMailer;
use crate::application::repositories::traits::SpendRepository;

const WARNED_AT_PERCENT: i64 = 80;

pub struct WarnOfSpendUseCase {
    ceiling: i64,
    spend_repository: Arc<dyn SpendRepository>,
    mailer: Option<Arc<dyn SpendMailer>>,
}

impl WarnOfSpendUseCase {
    /// `ceiling` is the one of everybody together.
    pub fn new(
        ceiling: i64,
        spend_repository: Arc<dyn SpendRepository>,
        mailer: Option<Arc<dyn SpendMailer>>,
    ) -> Self {
        Self {
            ceiling,
            spend_repository,
            mailer,
        }
    }

    /// Once a month. A failed e-mail stores nothing, so the next run sends it again.
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let today = clock::business_date(now);
        let month = today.replace_day(1).unwrap_or(today);
        if self.spend_repository.is_warned(month).await? {
            return Ok(());
        }
        let spent = self.spend_repository.total_spend(today).await?;
        if spent * 100 < self.ceiling * WARNED_AT_PERCENT {
            return Ok(());
        }
        tracing::error!("the chat used 80% of the ceiling of everybody this month");
        if let Some(mailer) = &self.mailer {
            let id = Uuid::from_u128(month.to_julian_day().unsigned_abs().into());
            mailer.warn(id).await?;
        }
        self.spend_repository.store_warning(month, now).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use time::macros::{date, datetime};

    use super::*;
    use crate::application::repositories::fakes::InMemorySpendRepository;
    use crate::enterprise::entities::ModelCall;

    const DECEMBER: OffsetDateTime = datetime!(2027-01-01 02:59 UTC);
    const JANUARY: OffsetDateTime = datetime!(2027-01-01 03:00 UTC);

    #[derive(Default)]
    struct Mailbox {
        is_down: Mutex<bool>,
        tried: Mutex<Vec<Uuid>>,
    }

    #[async_trait]
    impl SpendMailer for Mailbox {
        async fn warn(&self, id: Uuid) -> Result<(), UseCaseError> {
            self.tried.lock().unwrap().push(id);
            match *self.is_down.lock().unwrap() {
                true => Err(UseCaseError::Internal("the e-mail service is down".into())),
                false => Ok(()),
            }
        }
    }

    fn spend(repository: &InMemorySpendRepository, amount: i64, started_at: OffsetDateTime) {
        let call = ModelCall {
            id: Uuid::now_v7(),
            workspace_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            answer_id: Uuid::now_v7(),
            model: "invented-model",
            reserved: amount,
            started_at,
        };
        repository.calls.lock().unwrap().push((call, None));
    }

    #[tokio::test]
    async fn warns_once_a_month_at_80_percent_of_what_every_account_spent() {
        let repository = Arc::new(InMemorySpendRepository::default());
        let mailbox = Arc::new(Mailbox::default());
        let warn = WarnOfSpendUseCase::new(100, repository.clone(), Some(mailbox.clone()));
        let sent = async |now| {
            warn.handle(now).await.unwrap();
            mailbox.tried.lock().unwrap().len()
        };
        spend(&repository, 40, DECEMBER);
        spend(&repository, 39, DECEMBER);
        assert_eq!(sent(DECEMBER).await, 0);
        spend(&repository, 1, DECEMBER);
        assert_eq!([sent(DECEMBER).await, sent(DECEMBER).await], [1, 1]);
        assert_eq!(sent(JANUARY).await, 1);
        spend(&repository, 95, JANUARY);
        assert_eq!([sent(JANUARY).await, sent(JANUARY).await], [2, 2]);
        let tried = mailbox.tried.lock().unwrap();
        assert_ne!(tried[0], tried[1]);
    }

    #[tokio::test]
    async fn a_failed_email_goes_again_as_the_same_one_also_after_a_restart() {
        let repository = Arc::new(InMemorySpendRepository::default());
        let mailbox = Arc::new(Mailbox::default());
        let warn = WarnOfSpendUseCase::new(100, repository.clone(), Some(mailbox.clone()));
        spend(&repository, 80, DECEMBER);
        *mailbox.is_down.lock().unwrap() = true;
        assert!(warn.handle(DECEMBER).await.is_err());
        assert!(repository.warnings.lock().unwrap().is_empty());
        *mailbox.is_down.lock().unwrap() = false;
        let warn = WarnOfSpendUseCase::new(100, repository.clone(), Some(mailbox.clone()));
        warn.handle(DECEMBER).await.unwrap();
        let tried = mailbox.tried.lock().unwrap().clone();
        assert_eq!(tried, [tried[0], tried[0]]);
    }

    #[tokio::test]
    async fn without_an_address_it_only_goes_to_the_log_and_once() {
        let repository = Arc::new(InMemorySpendRepository::default());
        let warn = WarnOfSpendUseCase::new(100, repository.clone(), None);
        spend(&repository, 80, DECEMBER);
        for _ in 0..2 {
            warn.handle(DECEMBER).await.unwrap();
        }
        assert_eq!(
            *repository.warnings.lock().unwrap(),
            [date!(2026 - 12 - 01)]
        );
    }
}
