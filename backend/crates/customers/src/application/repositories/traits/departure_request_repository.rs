use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Departed, ShownToErase};
use crate::application::ports::AccountPeople;
use crate::enterprise::entities::DataBlock;
use crate::enterprise::value_objects::DocumentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerRequestKind {
    Correction,
    Erasure,
}

impl CustomerRequestKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Correction => "correction",
            Self::Erasure => "erasure",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Correction, Self::Erasure]
            .into_iter()
            .find(|kind| kind.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerRequestAnswer {
    Done,
    Contested,
    /// It ended without an answer of its own, and what waited was erased.
    Expired,
    /// The agency gave it up, or it fell, while the customer was held.
    Cancelled,
}

impl CustomerRequestAnswer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Contested => "contested",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Done, Self::Contested, Self::Expired, Self::Cancelled]
            .into_iter()
            .find(|answer| answer.as_str() == value)
    }
}

/// One number typed whole. It may be read as more than one kind.
pub struct SearchedNumber {
    pub documents: Vec<String>,
    pub whatsapp: Option<String>,
}

/// All the agency reads of a customer who left: never whether they arrived or wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartedCustomer {
    pub departure_id: Uuid,
    pub contact_id: Uuid,
    pub user_id: Uuid,
    pub left_at: OffsetDateTime,
}

pub struct NewCustomerRequest {
    pub departure_id: Uuid,
    pub contact_id: Uuid,
    pub kind: CustomerRequestKind,
    /// What to correct.
    pub note: Option<String>,
    /// Only counts for an erasure.
    pub shown: ShownToErase,
}

/// Why what waits is not erased yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KeptByRental {
    /// One that ended less than 5 years ago. The first day when it no longer keeps the customer.
    Until(Date),
    /// Without a day, because nobody knows when it ends [to confirm by legal].
    InForce,
}

impl KeptByRental {
    pub fn until(self) -> Option<Date> {
        match self {
            Self::Until(day) => Some(day),
            Self::InForce => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct CustomerRequest {
    pub id: Uuid,
    pub kind: CustomerRequestKind,
    /// The first name and the last initial. None after the answer.
    pub customer_name: Option<String>,
    pub note: Option<String>,
    pub recorded_at: OffsetDateTime,
    /// None: it has no term, because it is a correction, was answered or the customer arrived.
    pub answer_until: Option<Date>,
    pub has_arrived: bool,
    /// In the individual account of the person.
    pub arrived_contact_id: Option<Uuid>,
    pub answer: Option<(CustomerRequestAnswer, OffsetDateTime)>,
    /// It was answered or expired, and a rental still keeps the customer.
    pub kept_by: Option<KeptByRental>,
    pub contest_reason: Option<String>,
    /// Both None: the whole customer.
    pub block: Option<DataBlock>,
    pub document_kind: Option<DocumentKind>,
    /// Still in the agency: the answer counts there too, and the agency reads it.
    pub is_held: bool,
    /// This person had removed the customer before leaving: they stay in the agency, where the answer
    /// counts as for a held one, and never go.
    pub was_removed: bool,
    /// The agency erased the customer, or the item, who was still there: nothing of it goes any more.
    pub was_applied: bool,
    /// The agency has the written request, and contesting does not stop a held one.
    pub is_attached: bool,
    /// Contested before leaving, which does not count for what this person takes.
    pub contested_before: bool,
    /// This person recorded that the customer asked to be erased, whatever the agency answered.
    pub has_own_erasure_request: bool,
}

pub enum CustomerRequestReply {
    Done {
        /// Whether the page showed that the customer is already in the account of this person.
        saw_arrival: bool,
    },
    Contested {
        reason: String,
        /// Whether the page showed that the agency has the written request.
        saw_document: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomerRequestKey {
    pub departure_id: Uuid,
    pub request_id: Uuid,
}

pub struct UntoldRequest {
    pub request_id: Uuid,
    pub email_id: Uuid,
    pub user_id: Uuid,
    pub workspace_id: Uuid,
    pub member_id: Uuid,
    pub departure_id: Uuid,
    pub answer_until: Option<Date>,
    pub contested_before: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DueRequest {
    pub request_id: Uuid,
    pub departed: Departed,
}

/// What a customer who left with a broker asks the agency for (criterion 72).
#[async_trait]
pub trait DepartureRequestRepository: Send + Sync {
    /// Audited, whoever is found. Who already asked to be erased is not found again.
    async fn search(
        &self,
        actor: &Actor,
        number: &SearchedNumber,
        // Of who asks. By WhatsApp it has to be the name of the record too.
        name: Option<&str>,
    ) -> Result<Vec<DepartedCustomer>, UseCaseError>;

    /// The same words again, while open, are not another request. Answers the files of the agency to delete. The caller
    /// tells nobody whether there was any.
    async fn record(
        &self,
        actor: &Actor,
        new: NewCustomerRequest,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;

    /// None: not a departure of this person.
    async fn list(
        &self,
        user_id: Uuid,
        departure_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<CustomerRequest>>, UseCaseError>;

    async fn kind_of(
        &self,
        user_id: Uuid,
        key: CustomerRequestKey,
    ) -> Result<Option<CustomerRequestKind>, UseCaseError>;

    /// Once. A customer who arrived is only erased in the account they are in. Answers the day when what waits is
    /// erased, if a rental still keeps it.
    async fn answer(
        &self,
        user_id: Uuid,
        key: CustomerRequestKey,
        reply: CustomerRequestReply,
        now: OffsetDateTime,
    ) -> Result<Option<KeptByRental>, UseCaseError>;

    async fn untold(&self, today: Date) -> Result<Vec<UntoldRequest>, UseCaseError>;

    /// Whether an open request recorded until `since` still has no e-mail.
    async fn is_someone_unreached(&self, since: OffsetDateTime) -> Result<bool, UseCaseError>;

    /// False: another run took it, or it is not time to try again, or a correction of the same
    /// customer was told in the last day.
    async fn claim(&self, request_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError>;

    /// One e-mail tells every correction of the customer recorded until `now`.
    async fn told(&self, request_id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError>;

    /// The ones past the term, and the ones whose copy the agency still has.
    async fn due(&self, today: Date) -> Result<Vec<DueRequest>, UseCaseError>;

    /// Answers the files of the agency to delete. None when more would leave than was confirmed: `people` are
    /// asked to confirm again.
    async fn settle(
        &self,
        due: DueRequest,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;

    /// The customers to erase from what waits, that a rental kept when it was answered.
    async fn kept(&self) -> Result<Vec<(Departed, CustomerRequestAnswer)>, UseCaseError>;

    /// Nothing while the rental still keeps them, or when they are no longer there.
    async fn erase_kept(
        &self,
        departed: Departed,
        answer: CustomerRequestAnswer,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// What still found who left after the term of the copy of the agency, and only for so many days.
    async fn forget_documents(&self, today: Date) -> Result<(), UseCaseError>;
}
