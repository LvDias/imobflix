use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::attempt::Attempt;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Activity, ActivityTarget};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineFilter {
    Records,
    History,
    /// Only the ones with a state.
    Proposals,
}

#[derive(Clone, PartialEq, Eq)]
pub struct TimelineItem {
    pub activity: Activity,
    pub contact_name: Option<String>,
    pub property_title: Option<String>,
}

#[derive(Clone, Copy)]
pub struct ProposalAnswer<'a> {
    pub before: &'a Activity,
    pub after: &'a Activity,
    pub entry: &'a Activity,
}

#[async_trait]
pub trait ActivityRepository: Send + Sync {
    async fn find_record(&self, scope: Scope, id: Uuid) -> Result<Option<Activity>, UseCaseError>;

    async fn timeline(
        &self,
        scope: Scope,
        target: ActivityTarget,
        filter: Option<TimelineFilter>,
        with_referrals: bool,
        page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError>;

    /// Of the deals in progress. The ones still in time on `today` come first, and `contact_name` is the customer on the
    /// card of the deal.
    async fn open_proposals(
        &self,
        scope: Scope,
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError>;

    /// What the attempt already registered. 404 when it was removed, is out of the scope or came from somebody else.
    async fn registered_by(
        &self,
        scope: Scope,
        attempt: Attempt,
    ) -> Result<Option<Activity>, UseCaseError>;

    /// An attempt that already registered one answers as `registered_by`, and writes nothing.
    async fn insert(
        &self,
        scope: Scope,
        activity: &Activity,
        attempt: Option<Attempt>,
        event: &OutboxEvent,
    ) -> Result<Activity, UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        author_member_id: Option<Uuid>,
        before: &Activity,
        after: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// Whether this attempt already answered this proposal.
    async fn has_answered(
        &self,
        scope: Scope,
        attempt: Attempt,
        proposal_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// `entry` is the counter-offer or the line of the history: it and the new state are saved, or none. False when
    /// the attempt already registered it, and then nothing is written.
    async fn answer(
        &self,
        scope: Scope,
        answer: ProposalAnswer<'_>,
        attempt: Option<Attempt>,
        events: &[OutboxEvent],
    ) -> Result<bool, UseCaseError>;

    async fn remove(
        &self,
        scope: Scope,
        author_member_id: Option<Uuid>,
        activity: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
