use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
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
    async fn find_record(&self, scope: Scope, id: Uuid) -> Result<Option<Activity>, UseCaseError>;

    async fn timeline(
        &self,
        scope: Scope,
        target: ActivityTarget,
        filter: Option<TimelineFilter>,
        page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError>;

    async fn insert(
        &self,
        scope: Scope,
        activity: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        author_member_id: Option<Uuid>,
        before: &Activity,
        after: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        scope: Scope,
        author_member_id: Option<Uuid>,
        activity: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
