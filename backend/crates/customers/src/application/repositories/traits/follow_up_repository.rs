use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::attempt::Attempt;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Activity, FollowUp};

#[derive(Clone, PartialEq, Eq)]
pub struct FollowUpRecord {
    pub follow_up: FollowUp,
    pub contact_name: String,
    pub contact_whatsapp: Option<String>,
    pub property_title: Option<String>,
    pub contact_members: Vec<Uuid>,
    pub contact_has_left: bool,
    pub contact_is_removed: bool,
    pub assignee_is_in_deal: bool,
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
    NobodyOf {
        active: Vec<Uuid>,
        restricted: Vec<(Uuid, Uuid)>,
    },
}

pub struct FollowUpFilter {
    pub now: OffsetDateTime,
    pub when: Option<FollowUpWhen>,
    /// From one day to the other. Only with it do the completed ones come too.
    pub period: Option<(Date, Date)>,
    pub assignee: Option<FollowUpAssignee>,
    pub contact_id: Option<Uuid>,
    pub deal_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisitState {
    Scheduled,
    Happened,
}

pub struct Visits {
    pub records: Vec<FollowUpRecord>,
    /// Of every page, as the next one.
    pub total: u64,
    pub customers: u64,
}

#[async_trait]
pub trait FollowUpRepository: Send + Sync {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<FollowUpRecord>, UseCaseError>;

    async fn list(
        &self,
        scope: Scope,
        filter: &FollowUpFilter,
        page: PageRequest,
    ) -> Result<(Vec<FollowUpRecord>, u64), UseCaseError>;

    /// The ones to this property, of the scope as in `list_open`: scheduled, the earliest first, or happened, the
    /// last first. One happened while its line of the timeline is there and is a visit.
    async fn list_visits(
        &self,
        scope: Scope,
        property_id: Uuid,
        state: VisitState,
        page: PageRequest,
    ) -> Result<Visits, UseCaseError>;

    /// What the attempt already registered. 404 when it was removed, is out of the scope or came from somebody else.
    async fn registered_by(
        &self,
        scope: Scope,
        attempt: Attempt,
    ) -> Result<Option<FollowUpRecord>, UseCaseError>;

    /// An attempt that already registered one answers as `registered_by`, and writes nothing.
    async fn insert(
        &self,
        scope: Scope,
        assignee: Option<Scope>,
        follow_up: &FollowUp,
        attempt: Option<Attempt>,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError>;

    /// With `is_compared`, refused when the row is no longer as in `before`.
    async fn update(
        &self,
        scope: Scope,
        assignee: Option<Scope>,
        before: &FollowUp,
        after: &FollowUp,
        is_compared: bool,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError>;

    async fn complete(
        &self,
        scope: Scope,
        completed: &FollowUp,
        result: Option<&Activity>,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError>;

    async fn remove(
        &self,
        scope: Scope,
        follow_up: &FollowUp,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
