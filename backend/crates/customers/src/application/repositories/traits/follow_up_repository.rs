use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{Activity, FollowUp};

#[derive(Clone, PartialEq, Eq)]
pub struct FollowUpRecord {
    pub follow_up: FollowUp,
    pub contact_name: String,
    pub property_title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUpWhen {
    Late,
    Today,
    UntilToday,
    Next,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FollowUpAssignee {
    User(Uuid),
    NobodyOf(Vec<Uuid>),
}

pub struct FollowUpFilter {
    pub now: OffsetDateTime,
    pub when: Option<FollowUpWhen>,
    pub assignee: Option<FollowUpAssignee>,
    pub contact_id: Option<Uuid>,
    pub deal_id: Option<Uuid>,
}

#[async_trait]
pub trait FollowUpRepository: Send + Sync {
    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<FollowUpRecord>, UseCaseError>;

    async fn list_open(
        &self,
        workspace_id: Uuid,
        filter: &FollowUpFilter,
        page: PageRequest,
    ) -> Result<(Vec<FollowUpRecord>, u64), UseCaseError>;

    async fn insert(
        &self,
        follow_up: &FollowUp,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError>;

    async fn update(
        &self,
        before: &FollowUp,
        after: &FollowUp,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError>;

    async fn complete(
        &self,
        completed: &FollowUp,
        result: Option<&Activity>,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError>;

    async fn remove(&self, follow_up: &FollowUp, event: &OutboxEvent) -> Result<(), UseCaseError>;
}
