use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::{
    NoticeReader, OwnerNoticeRepository, WaitingInDepartures,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::OwnerNotice;

/// `waiting` stays full until `email_sent`, as the rows do.
#[derive(Default)]
pub struct InMemoryOwnerNoticeRepository {
    pub waiting: Mutex<Vec<NoticeReader>>,
    pub claimed: Mutex<Vec<(NoticeReader, Date)>>,
    pub seen: Mutex<Vec<Uuid>>,
    pub cleared: Mutex<Option<Date>>,
}

#[async_trait]
impl OwnerNoticeRepository for InMemoryOwnerNoticeRepository {
    async fn list(
        &self,
        _scope: Scope,
        _only_unseen: bool,
        _page: PageRequest,
    ) -> Result<(Vec<OwnerNotice>, u64), UseCaseError> {
        Ok((Vec::new(), 0))
    }

    async fn count_in_departures(
        &self,
        _workspace_id: Uuid,
    ) -> Result<WaitingInDepartures, UseCaseError> {
        Ok(WaitingInDepartures {
            customer_requests: 2,
            erasures_to_confirm: 1,
            deals_to_answer: 3,
        })
    }

    async fn mark_seen(&self, _scope: Scope, ids: &[Uuid]) -> Result<(), UseCaseError> {
        self.seen.lock().unwrap().extend(ids);
        Ok(())
    }

    async fn waiting_for_email(&self) -> Result<Vec<NoticeReader>, UseCaseError> {
        Ok(self.waiting.lock().unwrap().clone())
    }

    async fn claim_email(
        &self,
        reader: NoticeReader,
        day: Date,
        _now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        self.claimed.lock().unwrap().push((reader, day));
        Ok(Some(Uuid::now_v7()))
    }

    async fn email_sent(
        &self,
        reader: NoticeReader,
        _id: Uuid,
        _day: Date,
        _now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        self.waiting
            .lock()
            .unwrap()
            .retain(|other| *other != reader);
        Ok(())
    }

    async fn clear_emails(&self, before: Date) -> Result<(), UseCaseError> {
        *self.cleared.lock().unwrap() = Some(before);
        Ok(())
    }

    async fn erase_previous_before(&self, _limit: OffsetDateTime) -> Result<u64, UseCaseError> {
        Ok(0)
    }

    async fn delete_seen_before(&self, _limit: OffsetDateTime) -> Result<u64, UseCaseError> {
        Ok(0)
    }
}
