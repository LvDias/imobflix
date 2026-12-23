use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::{AgencyMember, OwnershipChange, OwnershipRequest, RequestStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestStep {
    pub contact_id: Uuid,
    pub change: OwnershipChange,
    pub status: RequestStatus,
    pub is_repeated: bool,
}

pub type RequestAudit<'a> =
    &'a (dyn Fn(RequestStep) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnershipAnswer {
    /// The version is of the contact the person was looking at: who is in charge decides what they lose.
    Accept {
        contact_version: i64,
    },
    Refuse,
    Cancel,
}

impl OwnershipAnswer {
    pub fn status(self) -> RequestStatus {
        match self {
            Self::Accept { .. } => RequestStatus::Accepted,
            Self::Refuse => RequestStatus::Refused,
            Self::Cancel => RequestStatus::Cancelled,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OwnershipRequestFilter {
    pub status: Option<RequestStatus>,
    /// Only what waits for the reader: the same rule as OwnershipChange::can_answer.
    pub is_answerable: bool,
}

pub struct NewOwnershipRequest<'a> {
    pub contact_id: Uuid,
    pub reason: Option<String>,
    pub team: &'a [AgencyMember],
}

#[derive(Clone, PartialEq, Eq)]
pub struct ListedOwnershipRequest {
    pub request: OwnershipRequest,
    /// None when the reader no longer sees the customer, and then the reason is None too.
    pub contact_name: Option<String>,
}

/// Who acts is the membership of the scope; author_id is the same person in the history.
#[async_trait]
pub trait OwnershipRequestRepository: Send + Sync {
    async fn open(
        &self,
        scope: Scope,
        author_id: Uuid,
        request: NewOwnershipRequest<'_>,
        audit: RequestAudit<'_>,
    ) -> Result<Uuid, UseCaseError>;

    async fn answer(
        &self,
        scope: Scope,
        author_id: Uuid,
        id: Uuid,
        answer: OwnershipAnswer,
        audit: RequestAudit<'_>,
    ) -> Result<(), UseCaseError>;

    async fn list(
        &self,
        scope: Scope,
        filter: OwnershipRequestFilter,
        page: PageRequest,
    ) -> Result<(Vec<ListedOwnershipRequest>, u64), UseCaseError>;
}
