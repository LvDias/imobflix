use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::CustomerRequestKind;
use crate::application::scope::Scope;
use crate::enterprise::entities::DataBlock;
use crate::enterprise::value_objects::DocumentKind;

/// What a customer asked for, and only this person can answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestToAnswer {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub kind: CustomerRequestKind,
    pub customer_name: Option<String>,
    /// Both None: the whole customer.
    pub block: Option<DataBlock>,
    pub document_kind: Option<DocumentKind>,
    pub recorded_at: OffsetDateTime,
    /// None: it has no term.
    pub answer_until: Option<Date>,
    pub is_attached: bool,
    pub asked: AskedOf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskedOf {
    /// Both the name and the reason are None when they do not see the customer now.
    Broker {
        reason: Option<String>,
    },
    WhoLeft(AskedOfWhoLeft),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedOfWhoLeft {
    pub departure_id: Uuid,
    pub member_id: Uuid,
    pub note: Option<String>,
    pub has_arrived: bool,
    pub is_held: bool,
    pub was_removed: bool,
    pub contested_before: bool,
    pub has_own_erasure_request: bool,
    /// Some property is of this departure, and never whether this customer is in one.
    pub has_properties: bool,
}

#[async_trait]
pub trait RequestToAnswerRepository: Send + Sync {
    /// The ones that the broker of `scope` can still contest.
    async fn of_broker(
        &self,
        scope: Scope,
        today: Date,
    ) -> Result<Vec<RequestToAnswer>, UseCaseError>;

    /// The open ones of every departure of this person.
    async fn of_who_left(
        &self,
        user_id: Uuid,
        today: Date,
    ) -> Result<Vec<RequestToAnswer>, UseCaseError>;
}
