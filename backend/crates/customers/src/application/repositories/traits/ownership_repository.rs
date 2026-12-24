use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, DataBlock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnershipReview {
    pub contact_id: Uuid,
    pub name: String,
    pub owner_member_id: Uuid,
    pub registered_at: OffsetDateTime,
    pub older_contact_id: Option<Uuid>,
}

pub type AssignmentOfContactAudit<'a> =
    &'a (dyn Fn(Option<Uuid>) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

#[async_trait]
pub trait OwnershipRepository: Send + Sync {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<Contact>, UseCaseError>;

    async fn assign(
        &self,
        scope: Scope,
        contact: &Contact,
        member_id: Option<Uuid>,
        audit: AssignmentOfContactAudit<'_>,
    ) -> Result<i64, UseCaseError>;

    async fn with_kept_value(
        &self,
        scope: Scope,
        contact: &Contact,
        block: DataBlock,
    ) -> Result<Option<Contact>, UseCaseError>;

    async fn restore(
        &self,
        scope: Scope,
        before: &Contact,
        after: &Contact,
        block: DataBlock,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn list_reviews(
        &self,
        scope: Scope,
        owner_member_id: Option<Uuid>,
        page: PageRequest,
    ) -> Result<(Vec<OwnershipReview>, u64), UseCaseError>;

    async fn review(
        &self,
        scope: Scope,
        id: Uuid,
        as_repeated: bool,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
}
