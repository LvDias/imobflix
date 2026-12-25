use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{CustomerRequestKind, DueRequest, SearchedNumber, ShownToErase};
use crate::application::ports::AccountPeople;

/// Where the customer is for the agency. The person who left is never told which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerPlace {
    /// Went with the broker: only the copy of the agency is left there.
    Left,
    Held,
    /// The broker had removed them before leaving.
    Removed,
}

impl CustomerPlace {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "left" => Some(Self::Left),
            "held" => Some(Self::Held),
            "removed" => Some(Self::Removed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownCustomer {
    pub contact_id: Uuid,
    /// The first name and the last initial, as the person who left knows them.
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnDeparture {
    pub departure_id: Uuid,
    pub user_id: Uuid,
}

pub struct NewBrokerRequest {
    pub from: OwnDeparture,
    pub contact_id: Uuid,
    pub kind: CustomerRequestKind,
    /// What to correct.
    pub note: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct BrokerRequest {
    pub id: Uuid,
    pub departure_id: Uuid,
    pub user_id: Uuid,
    pub left_at: OffsetDateTime,
    pub contact_id: Uuid,
    pub place: CustomerPlace,
    /// By its term, before anybody answered. The person is still in a property or an authorization.
    pub is_copy_erased: bool,
    /// An erasure that would wait: a property of who left names the person, and its copy is not made.
    pub waits_for_property_copy: bool,
    pub kind: CustomerRequestKind,
    pub customer_name: String,
    pub note: Option<String>,
    pub recorded_at: OffsetDateTime,
}

/// Of who left. Nothing goes until somebody confirms, or until a property has its copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingErasure {
    pub contact_id: Uuid,
    /// None: the agency has no copy of the customer any more.
    pub customer_name: Option<String>,
    pub departure_id: Uuid,
    /// Who left.
    pub user_id: Uuid,
    pub left_at: OffsetDateTime,
}

pub enum BrokerRequestAnswer {
    /// `saw_held`: whether the page said that everything is erased. Required to erase. `shown` only counts then.
    Done {
        saw_held: Option<bool>,
        shown: ShownToErase,
    },
    Refused {
        reason: String,
    },
}

/// What a person who left records that a customer asked them for (criterion 73).
#[async_trait]
pub trait BrokerRequestRepository: Send + Sync {
    /// The account of the departure. None: not one of this person.
    async fn workspace_of(&self, from: OwnDeparture) -> Result<Option<Uuid>, UseCaseError>;

    /// Only the ones this person brought to that account, by the number they knew. A number the agency
    /// wrote later finds nobody.
    async fn search(
        &self,
        from: OwnDeparture,
        number: &SearchedNumber,
    ) -> Result<Vec<KnownCustomer>, UseCaseError>;

    /// Repeated while open, or already on the way, it is not recorded again, and the caller answers the same.
    async fn record(
        &self,
        new: NewBrokerRequest,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// The open ones, the oldest first.
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<BrokerRequest>, UseCaseError>;

    /// More would leave of the properties than was confirmed. The first to leave first.
    async fn list_to_confirm(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<WaitingErasure>, UseCaseError>;

    /// Recorded after they left: the agency keeps the only copy of a property that names them. Not who a closed deal
    /// keeps, nor who is in `list_to_confirm`. The first to leave first.
    async fn list_waiting_for_property_copy(
        &self,
        workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<WaitingErasure>, UseCaseError>;

    /// None: not an open request of the account.
    async fn kind_of(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CustomerRequestKind>, UseCaseError>;

    /// Once. Answers the files of the agency to delete.
    async fn answer(
        &self,
        actor: &Actor,
        id: Uuid,
        answer: BrokerRequestAnswer,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;

    /// The open ones owner and admin were not told of lately, with the account.
    async fn to_remind(&self, now: OffsetDateTime) -> Result<Vec<(Uuid, Uuid)>, UseCaseError>;

    async fn remind(
        &self,
        id: Uuid,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// To erase, without an answer, of who the term already erased in the agency.
    async fn open_after_the_term(&self) -> Result<Vec<DueRequest>, UseCaseError>;

    /// Expired, when the person is not in any property nor authorization any more: a yes would erase nothing.
    async fn end_if_not_named(
        &self,
        due: DueRequest,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// The reason of a no given after the term. The term erases the ones from before it.
    async fn forget_refusals(&self, answered_until: OffsetDateTime) -> Result<(), UseCaseError>;

    /// Confirmed, and the agency still has its copy.
    async fn due(&self) -> Result<Vec<DueRequest>, UseCaseError>;

    /// Answers the files of the agency to delete. None when more would leave than was confirmed: `people` are
    /// asked to confirm again.
    async fn settle(
        &self,
        due: DueRequest,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;
}
