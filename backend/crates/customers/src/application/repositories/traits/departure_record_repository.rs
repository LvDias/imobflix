use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::enterprise::entities::{ContestReason, HoldReason};
use crate::enterprise::value_objects::Fee;

/// Who reads or answers: the person who left, in no account, or the agency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepartureSide {
    Person(Uuid),
    Agency(Uuid),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartureSummary {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub member_id: Uuid,
    pub left_at: OffsetDateTime,
    /// None when the person left by themselves.
    pub ended_by_member_id: Option<Uuid>,
    pub hold_days: Option<i16>,
    pub held_deals: i64,
    /// Recorded by the agency, without an answer of the person.
    pub commissions_to_answer: i64,
    pub contests_to_answer: i64,
    pub without_commission: i64,
    /// Requests of customers on the page, without an answer of the person. Never shown to the agency.
    pub open_requests: i64,
    /// The first day on which silence erases one of them.
    pub requests_until: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldState {
    InProgress,
    Closed,
    /// It left with the customer.
    Returned,
    /// It stayed, because it is of the agency: how it ended is not said.
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettledHold {
    pub reasons: Vec<HoldReason>,
    pub until: Date,
    pub state: HoldState,
    pub ended_on: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommissionAnswer {
    Accepted,
    Disagreed,
}

impl CommissionAnswer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Disagreed => "disagreed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Accepted, Self::Disagreed]
            .into_iter()
            .find(|answer| answer.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContestAnswer {
    /// Of a hold.
    Kept,
    /// Of the commission asked for a deal that ended before the departure.
    Accepted,
    Refused,
}

impl ContestAnswer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::Accepted => "accepted",
            Self::Refused => "refused",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Kept, Self::Accepted, Self::Refused]
            .into_iter()
            .find(|answer| answer.as_str() == value)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct RecordedCommission {
    pub id: Uuid,
    pub value: Fee,
    pub recorded_on: Date,
    pub answer: Option<(CommissionAnswer, Date)>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Contest {
    /// None after the data of a customer of the deal was erased.
    pub reason: Option<String>,
    pub asked: Option<Fee>,
    pub contested_on: Date,
    pub answer: Option<(ContestAnswer, Date)>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SettledDeal {
    pub deal_id: Uuid,
    pub is_seen: bool,
    pub property_title: Option<String>,
    /// Already cut for who reads.
    pub customer_name: Option<String>,
    pub has_left: bool,
    pub can_open: bool,
    pub has_assignee: bool,
    pub hold: Option<SettledHold>,
    pub takes_commission: bool,
    pub commission: Option<RecordedCommission>,
    pub contestable: Option<(ContestReason, Date)>,
    pub contest: Option<Contest>,
}

/// Of the broker. Only the code, and the same whatever the agency does with what it kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartedProperty {
    pub code: String,
    pub has_left: bool,
}

/// One deal of one departure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementKey {
    pub departure_id: Uuid,
    pub deal_id: Uuid,
}

#[async_trait]
pub trait DepartureRecordRepository: Send + Sync {
    /// Newest first.
    async fn list(
        &self,
        side: DepartureSide,
        page: PageRequest,
    ) -> Result<(Vec<DepartureSummary>, u64), UseCaseError>;

    async fn find(
        &self,
        side: DepartureSide,
        departure_id: Uuid,
    ) -> Result<Option<(DepartureSummary, Vec<SettledDeal>, Vec<DepartedProperty>)>, UseCaseError>;

    /// The newest one counts, and may be recorded again until the person accepts it.
    /// `replaces`: the newest one the page showed, so two people do not overwrite each other.
    async fn record_commission(
        &self,
        actor: &Actor,
        key: SettlementKey,
        value: Fee,
        replaces: Option<Uuid>,
    ) -> Result<(), UseCaseError>;

    /// `commission_id`: the one the person read.
    async fn answer_commission(
        &self,
        user_id: Uuid,
        key: SettlementKey,
        commission_id: Uuid,
        answer: CommissionAnswer,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// Once. `asked` only for a deal that ended before the departure. The reason is not kept when
    /// someone of the deal was already anonymized.
    async fn contest(
        &self,
        user_id: Uuid,
        key: SettlementKey,
        reason: String,
        asked: Option<Fee>,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn answer_contest(
        &self,
        actor: &Actor,
        key: SettlementKey,
        answer: ContestAnswer,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;
}
