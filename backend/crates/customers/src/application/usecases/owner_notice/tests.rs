use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{Actor, Channel, PageRequest, UseCaseError, clock};
use time::Duration;
use uuid::Uuid;

use super::list::{ListOwnerNoticesRequest, ListOwnerNoticesUseCase};
use super::mark_seen::{MarkOwnerNoticesSeenRequest, MarkOwnerNoticesSeenUseCase};
use super::send_emails::SendOwnerNoticeEmailsUseCase;
use crate::application::ports::fakes::InMemoryPropertyDirectory;
use crate::application::ports::{ErasureEmail, OwnerNoticeEmail, OwnerNoticeMailer};
use crate::application::repositories::fakes::InMemoryOwnerNoticeRepository;
use crate::application::repositories::traits::{NoticeReader, WaitingInDepartures};
use crate::test_support::actor;

#[tokio::test]
async fn only_a_member_of_an_agency_who_reads_customers_has_notices() {
    let notices = Arc::new(InMemoryOwnerNoticeRepository::default());
    let properties = Arc::new(InMemoryPropertyDirectory::default());
    let list = ListOwnerNoticesUseCase::new(notices.clone(), properties);
    let mark = MarkOwnerNoticesSeenUseCase::new(notices.clone());
    let reader = actor(Uuid::now_v7(), &["customer:read"]);
    let broker = reader.clone().in_agency(Uuid::now_v7());
    let without = actor(Uuid::now_v7(), &[]).in_agency(Uuid::now_v7());
    let ids = vec![Uuid::now_v7()];
    let read = || ListOwnerNoticesRequest {
        only_unseen: true,
        page: PageRequest::default(),
    };
    for refused in [&reader, &without] {
        let listed = list.handle(refused, read()).await;
        assert_eq!(listed.err().unwrap().status(), 403);
        let request = MarkOwnerNoticesSeenRequest { ids: ids.clone() };
        assert_eq!(
            mark.handle(refused, request).await.unwrap_err().status(),
            403
        );
    }
    assert_eq!(list.handle(&broker, read()).await.unwrap().meta.total, 0);
    let many = MarkOwnerNoticesSeenRequest {
        ids: vec![Uuid::now_v7(); 101],
    };
    assert_eq!(mark.handle(&broker, many).await.unwrap_err().status(), 422);
    assert!(notices.seen.lock().unwrap().is_empty());
    let request = MarkOwnerNoticesSeenRequest { ids: ids.clone() };
    mark.handle(&broker, request).await.unwrap();
    assert_eq!(*notices.seen.lock().unwrap(), ids);
}

#[tokio::test]
async fn only_who_may_answer_reads_how_many_wait() {
    let notices = Arc::new(InMemoryOwnerNoticeRepository::default());
    let properties = Arc::new(InMemoryPropertyDirectory::default());
    let list = ListOwnerNoticesUseCase::new(notices, properties);
    let both = ["customer:read", "customer:manage"];
    let member = |permissions: &[&str], channel| {
        let permissions = permissions.iter().map(|one| one.to_string()).collect();
        Actor::new(Uuid::now_v7(), Uuid::now_v7(), permissions, channel).in_agency(Uuid::now_v7())
    };
    let waiting = WaitingInDepartures {
        customer_requests: 2,
        erasures_to_confirm: 1,
        deals_to_answer: 3,
    };
    for (who, expected) in [
        (member(&both, Channel::Web), Some(waiting)),
        (member(&both[..1], Channel::Web), None),
        (member(&both, Channel::Mcp), None),
    ] {
        let request = ListOwnerNoticesRequest {
            only_unseen: true,
            page: PageRequest::default(),
        };
        let listed = list.handle(&who, request).await.unwrap();
        assert_eq!(listed.waiting_in_departures, expected);
    }
}

/// Answers by the member: refused, no longer in the account, or delivered.
struct Mailer {
    refused: Uuid,
    gone: Uuid,
    sent: Mutex<Vec<OwnerNoticeEmail>>,
}

#[async_trait]
impl OwnerNoticeMailer for Mailer {
    async fn send(&self, email: &OwnerNoticeEmail) -> Result<(), UseCaseError> {
        if email.member_id == self.refused {
            return Err(UseCaseError::Internal("email_refused".into()));
        }
        if email.member_id == self.gone {
            return Err(UseCaseError::NotFound("member"));
        }
        self.sent.lock().unwrap().push(email.clone());
        Ok(())
    }

    async fn send_erasure(&self, email: &ErasureEmail) -> Result<(), UseCaseError> {
        self.send(&email.to).await
    }
}

#[tokio::test]
async fn one_refused_email_stays_waiting_and_does_not_hold_the_others() {
    let workspace_id = Uuid::now_v7();
    let [refused, gone, other] = [(); 3].map(|()| NoticeReader {
        workspace_id,
        member_id: Uuid::now_v7(),
    });
    let notices = Arc::new(InMemoryOwnerNoticeRepository::default());
    *notices.waiting.lock().unwrap() = vec![refused, gone, other];
    let mailer = Arc::new(Mailer {
        refused: refused.member_id,
        gone: gone.member_id,
        sent: Mutex::default(),
    });
    let emails = SendOwnerNoticeEmailsUseCase::new(notices.clone(), mailer.clone());
    let midnight = clock::next_business_day_start(clock::now());
    let day = clock::business_date(midnight);

    emails
        .handle(midnight + Duration::minutes(479))
        .await
        .unwrap();
    assert!(notices.claimed.lock().unwrap().is_empty());
    let cleared = *notices.cleared.lock().unwrap();
    assert_eq!(cleared, Some(day - Duration::days(30)));

    emails.handle(midnight + Duration::hours(8)).await.unwrap();
    let claimed = notices.claimed.lock().unwrap().clone();
    assert_eq!(claimed, [refused, gone, other].map(|reader| (reader, day)));
    assert_eq!(*notices.waiting.lock().unwrap(), [refused]);
    let sent = mailer.sent.lock().unwrap();
    assert_eq!((sent.len(), sent[0].member_id), (1, other.member_id));
}
