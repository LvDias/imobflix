use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Activity, ActivityTarget};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineFilter {
    Records,
    History,
}

#[derive(Clone, PartialEq, Eq)]
pub struct TimelineItem {
    pub activity: Activity,
    pub contact_name: Option<String>,
    pub property_title: Option<String>,
}

#[async_trait]
pub trait ActivityRepository: Send + Sync {
    async fn find_record(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Activity>, UseCaseError>;

    async fn timeline(
        &self,
        workspace_id: Uuid,
        target: ActivityTarget,
        filter: Option<TimelineFilter>,
        page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError>;

    async fn insert(&self, activity: &Activity, event: &OutboxEvent) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        before: &Activity,
        after: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(&self, activity: &Activity, event: &OutboxEvent) -> Result<(), UseCaseError>;
}
