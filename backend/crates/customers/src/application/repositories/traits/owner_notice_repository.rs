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

#[async_trait]
pub trait OwnerNoticeRepository: Send + Sync {
    async fn list(
        &self,
        scope: Scope,
        only_unseen: bool,
        page: PageRequest,
    ) -> Result<(Vec<OwnerNotice>, u64), UseCaseError>;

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
}
