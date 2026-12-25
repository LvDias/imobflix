use std::collections::BTreeMap;
use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::{ChargeDesk, responsible};
use crate::application::ports::{ChargeMailer, ChargeNoticeEmail, ChargeNoticeLine};
use crate::enterprise::entities::{ChargeStatus, RecurringCharge};

const FIRST_HOUR: u8 = 8;
const EMAIL_RETENTION: Duration = Duration::days(30);

pub struct SendChargeNoticesRequest {
    pub workspace_id: Uuid,
    pub now: OffsetDateTime,
}

pub struct SendChargeNoticesUseCase {
    desk: ChargeDesk,
    mailer: Arc<dyn ChargeMailer>,
}

impl SendChargeNoticesUseCase {
    pub fn new(desk: ChargeDesk, mailer: Arc<dyn ChargeMailer>) -> Self {
        Self { desk, mailer }
    }

    pub async fn workspaces(&self) -> Result<Vec<Uuid>, UseCaseError> {
        self.desk.charge_repository.workspaces_with_notices().await
    }

    pub async fn clean_up(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        self.desk
            .charge_repository
            .clear_emails(clock::business_date(now) - EMAIL_RETENTION)
            .await
    }

    pub async fn handle(&self, request: SendChargeNoticesRequest) -> Result<(), UseCaseError> {
        let SendChargeNoticesRequest { workspace_id, now } = request;
        if clock::business_time(now).hour() < FIRST_HOUR {
            return Ok(());
        }
        let today = clock::business_date(now);
        for (user_id, charges) in self.charges_by_person(workspace_id, now).await? {
            let claimed = self
                .desk
                .charge_repository
                .claim_email(workspace_id, user_id, today, now)
                .await?;
            let Some(id) = claimed else {
                continue;
            };
            let email = ChargeNoticeEmail {
                id,
                workspace_id,
                user_id,
                charges: charges
                    .iter()
                    .map(|charge| ChargeNoticeLine {
                        name: charge.data().name.clone(),
                        due_date: charge.data().next_due_date(),
                        is_late: charge.data().status(today) == ChargeStatus::Late,
                    })
                    .collect(),
            };
            match self.mailer.send(&email).await {
                Ok(()) | Err(UseCaseError::NotFound(_)) => {
                    self.desk
                        .charge_repository
                        .email_sent(workspace_id, id, now)
                        .await?;
                }
                Err(error) => {
                    tracing::warn!(%id, %error, "charge notice was not sent, will retry");
                }
            }
        }
        Ok(())
    }

    async fn charges_by_person(
        &self,
        workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<BTreeMap<Uuid, Vec<RecurringCharge>>, UseCaseError> {
        let today = clock::business_date(now);
        let people = self.desk.people(workspace_id).await?;
        let Some(owner) = people
            .iter()
            .find(|person| person.member.is_owner && !person.member.is_person_removed)
        else {
            return Ok(BTreeMap::new());
        };
        let book_ids: Vec<Uuid> = owner.book_ids.iter().copied().collect();
        let mut charges = self
            .desk
            .charge_repository
            .list(workspace_id, &book_ids)
            .await?;
        charges.retain(|charge| charge.data().gives_notice(today));
        charges.sort_by_key(|charge| (charge.data().next_due_date(), charge.id()));
        let mut by_person: BTreeMap<Uuid, Vec<RecurringCharge>> = BTreeMap::new();
        for charge in charges {
            let recipient = responsible(&people, &charge)
                .filter(|member| !member.is_person_removed)
                .unwrap_or(&owner.member);
            by_person.entry(recipient.user_id).or_default().push(charge);
        }
        Ok(by_person)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use time::Date;
    use time::macros::{date, datetime};

    use super::*;
    use crate::application::ports::{FinanceMember, InMemoryChargeMailer};
    use crate::application::usecases::charge::scene::Scene;
    use crate::enterprise::entities::ChargeData;

    const EIGHT: OffsetDateTime = datetime!(2026-01-15 11:00 UTC);

    struct Job {
        scene: Scene,
        mailer: Arc<InMemoryChargeMailer>,
        use_case: SendChargeNoticesUseCase,
    }

    impl Job {
        fn new() -> Self {
            let scene = Scene::new();
            let mailer = Arc::new(InMemoryChargeMailer::default());
            Self {
                use_case: SendChargeNoticesUseCase::new(scene.desk.clone(), mailer.clone()),
                scene,
                mailer,
            }
        }

        fn late(&self, name: &str, paid_until: Date) -> RecurringCharge {
            self.scene.store(ChargeData {
                name: name.into(),
                paid_until: Some(paid_until),
                ..self.scene.data()
            })
        }

        async fn run(&self, now: OffsetDateTime) -> Vec<(Uuid, Vec<String>)> {
            let before = self.mailer.sent().len();
            for workspace_id in self.use_case.workspaces().await.unwrap() {
                let request = SendChargeNoticesRequest { workspace_id, now };
                self.use_case.handle(request).await.unwrap();
            }
            self.mailer.sent()[before..]
                .iter()
                .map(|email| {
                    let names = email.charges.iter().map(|line| line.name.clone());
                    (email.user_id, names.collect())
                })
                .collect()
        }
    }

    #[tokio::test]
    async fn one_email_per_person_per_day_from_eight_with_all_their_charges() {
        let job = Job::new();
        job.late("Aluguel", date!(2025 - 12 - 10));
        job.late("Internet", date!(2025 - 10 - 10));
        job.scene.store(job.scene.data());
        let member = job.scene.member.user_id;

        assert_eq!(job.run(EIGHT - Duration::SECOND).await, []);
        let names = vec!["Internet".to_string(), "Aluguel".to_string()];
        assert_eq!(job.run(EIGHT).await, [(member, names.clone())]);
        let line = &job.mailer.sent()[0].charges[0];
        assert_eq!((line.due_date, line.is_late), (date!(2025 - 11 - 10), true));
        assert_eq!(job.run(EIGHT + Duration::hours(12)).await, []);
        assert_eq!(job.run(EIGHT + Duration::DAY).await, [(member, names)]);
    }

    #[tokio::test]
    async fn a_failed_email_is_tried_again_the_same_day_and_does_not_stop_the_others() {
        let job = Job::new();
        job.late("Aluguel", date!(2025 - 12 - 10));
        job.scene.store(ChargeData {
            name: "Escola".into(),
            paid_until: Some(date!(2025 - 12 - 10)),
            ..job.scene.personal_data()
        });
        let (titular, member) = (job.scene.titular.user_id, job.scene.member.user_id);
        for refused in [titular, member] {
            job.mailer.refuse(vec![refused]);
            let day = if refused == titular { 0 } else { 1 };
            let now = EIGHT + Duration::days(day);
            let sent = job.run(now).await;
            assert_eq!(sent.len(), 1);
            assert_ne!(sent[0].0, refused);
            job.mailer.refuse(vec![]);
            assert_eq!(job.run(now + Duration::minutes(1)).await, []);
            let retried = job.run(now + Duration::HOUR).await;
            assert_eq!(retried.len(), 1);
            assert_eq!(retried[0].0, refused);
            assert_eq!(job.run(now + Duration::hours(3)).await, []);
        }
    }

    #[derive(Default)]
    struct NobodyToReceive(AtomicUsize);

    #[async_trait]
    impl ChargeMailer for NobodyToReceive {
        async fn send(&self, _: &ChargeNoticeEmail) -> Result<(), UseCaseError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Err(UseCaseError::NotFound("user"))
        }
    }

    #[tokio::test]
    async fn the_email_of_who_was_removed_is_not_tried_again_that_day() {
        let job = Job::new();
        job.late("Aluguel", date!(2025 - 12 - 10));
        let mailer = Arc::new(NobodyToReceive::default());
        let use_case = SendChargeNoticesUseCase::new(job.scene.desk.clone(), mailer.clone());
        let workspace_id = job.scene.owner.workspace_id();

        for (hours, tries) in [(0, 1), (3, 1), (24, 2)] {
            let now = EIGHT + Duration::hours(hours);
            let request = SendChargeNoticesRequest { workspace_id, now };
            use_case.handle(request).await.unwrap();
            assert_eq!(mailer.0.load(Ordering::Relaxed), tries, "{hours}");
        }
    }

    #[tokio::test]
    async fn a_book_lost_between_two_attempts_goes_to_the_owner_and_never_to_who_lost_it() {
        let job = Job::new();
        job.late("Aluguel", date!(2025 - 12 - 10));
        let (titular, member) = (job.scene.titular.user_id, job.scene.member.user_id);
        job.mailer.refuse(vec![member]);
        assert_eq!(job.run(EIGHT).await, []);

        let again = crate::test_support::member(member);
        let people = vec![job.scene.titular.clone(), again];
        job.scene
            .members
            .set(job.scene.owner.workspace_id(), people);
        job.mailer.refuse(vec![]);
        let sent = job.run(EIGHT + Duration::HOUR).await;
        assert_eq!(sent, [(titular, vec!["Aluguel".to_string()])]);
    }

    #[tokio::test]
    async fn the_charges_of_who_closed_their_account_go_to_the_owner_unless_it_is_the_owner() {
        let job = Job::new();
        job.late("Aluguel", date!(2025 - 12 - 10));
        let (titular, member) = (job.scene.titular.clone(), job.scene.member.clone());
        let closed = |person: &FinanceMember| FinanceMember {
            is_person_removed: true,
            ..person.clone()
        };
        let workspace_id = job.scene.owner.workspace_id();

        let people = vec![titular.clone(), closed(&member)];
        job.scene.members.set(workspace_id, people);
        let sent = job.run(EIGHT).await;
        assert_eq!(sent, [(titular.user_id, vec!["Aluguel".to_string()])]);

        let people = vec![closed(&titular), closed(&member)];
        job.scene.members.set(workspace_id, people);
        assert_eq!(job.run(EIGHT + Duration::DAY).await, []);
    }

    #[tokio::test]
    async fn a_charge_paid_between_two_attempts_leaves_the_email() {
        let job = Job::new();
        let paid = job.late("Aluguel", date!(2025 - 12 - 10));
        let other = job.late("Internet", date!(2025 - 12 - 10));
        let member = job.scene.member.user_id;
        job.mailer.refuse(vec![member]);
        assert_eq!(job.run(EIGHT).await, []);
        job.mailer.refuse(vec![]);

        let due_date = date!(2026 - 01 - 10);
        job.scene.pay(paid.id(), due_date).await.unwrap();
        let sent = job.run(EIGHT + Duration::HOUR).await;
        assert_eq!(sent, [(member, vec!["Internet".to_string()])]);

        job.mailer.refuse(vec![member]);
        let tomorrow = EIGHT + Duration::DAY;
        assert_eq!(job.run(tomorrow).await, []);
        job.mailer.refuse(vec![]);
        job.scene.pay(other.id(), due_date).await.unwrap();
        assert_eq!(job.run(tomorrow + Duration::HOUR).await, []);
    }

    #[tokio::test]
    async fn an_account_without_an_owner_sends_nothing() {
        let job = Job::new();
        job.late("Aluguel", date!(2025 - 12 - 10));
        let workspace_id = job.scene.owner.workspace_id();
        job.scene.members.set(workspace_id, vec![]);
        assert_eq!(job.run(EIGHT).await, []);
    }
}
