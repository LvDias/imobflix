use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::{AddressRequest, EndCause, Status};

/// Which column of the two accounts of a request is the own one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Party {
    Asker(Uuid),
    Captor(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    Open,
    Released,
    Closed,
}

pub struct NewRequest {
    pub action_id: Uuid,
    pub asked_by_member_id: Uuid,
    /// Of now, and open.
    pub request: AddressRequest,
    /// The live one of this account in this offer, when one of its numbers is old.
    pub dead: Option<(Uuid, EndCause)>,
    pub record: OutboxEvent,
}

pub enum Asked {
    /// Or the one that this key made before.
    Stored(Box<AddressRequest>),
    AlreadyLive,
    OnlyFrom(Date),
    CaptorHasTooMany,
    DayIsFull,
}

pub struct Answer {
    pub at: OffsetDateTime,
    pub member_id: Uuid,
    /// The version of the mark that the owner agreed, and the last day.
    pub released: Option<(i16, Date)>,
}

/// What a person does with a live request.
pub struct Change {
    pub status: Status,
    pub answer: Option<Answer>,
    pub ended: Option<(OffsetDateTime, Option<EndCause>)>,
    pub record: OutboxEvent,
}

/// What ends without a person. The cause already written stays, and a date that went by first is the cause.
pub enum Ending<'a> {
    Request(Uuid, EndCause),
    Offer(Uuid),
    /// Only the requests with a smaller number: the event may be late.
    Reader {
        offer_id: Uuid,
        workspace_id: Uuid,
        epoch: i64,
        cause: EndCause,
    },
    PastDate,
    /// Of accounts that did not take part at this instant. A request made after it is of who came back.
    Accounts(&'a [Uuid], OffsetDateTime),
    /// The numbers of the accounts now.
    OldNumbers(&'a BTreeMap<Uuid, i64>),
}

/// A request that nobody else changes until it is dropped or stored.
#[async_trait]
pub trait LockedRequest: Send {
    fn request(&self) -> &AddressRequest;

    async fn change(self: Box<Self>, change: Change) -> Result<AddressRequest, UseCaseError>;

    /// The day and the audit record together. When it answers, both are stored.
    async fn open_address(
        self: Box<Self>,
        now: OffsetDateTime,
        member_id: Uuid,
        record: OutboxEvent,
    ) -> Result<(), UseCaseError>;
}

#[async_trait]
pub trait RequestRepository: Send + Sync {
    async fn find(&self, party: Party, id: Uuid) -> Result<Option<AddressRequest>, UseCaseError>;

    async fn by_action(
        &self,
        asker_workspace_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<AddressRequest>, UseCaseError>;

    /// The last one of this account in this offer. A live one is always the last.
    async fn latest(
        &self,
        asker_workspace_id: Uuid,
        offer_id: Uuid,
    ) -> Result<Option<AddressRequest>, UseCaseError>;

    /// Newest first.
    async fn list(
        &self,
        party: Party,
        situation: Option<Situation>,
        page: PageRequest,
        now: OffsetDateTime,
    ) -> Result<(Vec<AddressRequest>, u64), UseCaseError>;

    async fn waiting(
        &self,
        captor_workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<u64, UseCaseError>;

    /// The news of one side that nobody of the account opened: five, oldest first.
    async fn unseen(
        &self,
        party: Party,
        now: OffsetDateTime,
    ) -> Result<Vec<AddressRequest>, UseCaseError>;

    async fn mark_seen(
        &self,
        party: Party,
        ids: &[Uuid],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn ask(&self, new: NewRequest) -> Result<Asked, UseCaseError>;

    async fn lock(
        &self,
        party: Party,
        id: Uuid,
    ) -> Result<Option<Box<dyn LockedRequest>>, UseCaseError>;

    /// How many it ended. Repeating it ends nothing more.
    async fn end(&self, ending: Ending<'_>, now: OffsetDateTime) -> Result<u64, UseCaseError>;

    /// Both sides of what is open or released.
    async fn live_accounts(&self) -> Result<BTreeSet<Uuid>, UseCaseError>;
}
