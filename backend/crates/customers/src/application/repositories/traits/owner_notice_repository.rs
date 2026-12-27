use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::OwnerNotice;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct NoticeReader {
    pub workspace_id: Uuid,
    pub member_id: Uuid,
}

/// What who left still waits for, by its state: reading the notices changes nothing here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingInDepartures {
    pub customer_requests: u64,
    /// More would leave of the properties than was confirmed.
    pub erasures_to_confirm: u64,
    /// The sum of the one of `DepartureSummary`.
    pub deals_to_answer: u64,
}

#[async_trait]
pub trait OwnerNoticeRepository: Send + Sync {
    async fn list(
        &self,
        scope: Scope,
        only_unseen: bool,
        page: PageRequest,
    ) -> Result<(Vec<OwnerNotice>, u64), UseCaseError>;

    /// As many as `BrokerRequestRepository` has in `list` and in `list_to_confirm`, without their limit.
    async fn count_in_departures(
        &self,
        workspace_id: Uuid,
    ) -> Result<WaitingInDepartures, UseCaseError>;

    async fn mark_seen(&self, scope: Scope, ids: &[Uuid]) -> Result<(), UseCaseError>;

    /// Of every workspace: only for the job.
    async fn waiting_for_email(&self) -> Result<Vec<NoticeReader>, UseCaseError>;

    async fn claim_email(
        &self,
        reader: NoticeReader,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError>;

    /// What arrived after `now` waits for the e-mail of the next day.
    async fn email_sent(
        &self,
        reader: NoticeReader,
        id: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn clear_emails(&self, before: Date) -> Result<(), UseCaseError>;

    /// The replaced values of changes before `limit`, in every workspace. Some at a time: how many, and 0 at the end.
    async fn erase_previous_before(&self, limit: OffsetDateTime) -> Result<u64, UseCaseError>;

    /// The notices seen before `limit`, as `erase_previous_before`.
    async fn delete_seen_before(&self, limit: OffsetDateTime) -> Result<u64, UseCaseError>;
}
