use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::Label;

pub struct LabelUsage {
    pub label: Label,
    pub contacts: u64,
    pub deals: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTarget {
    Contact(Uuid),
    Deal(Uuid),
}

impl LabelTarget {
    pub fn not_found(self) -> UseCaseError {
        UseCaseError::NotFound(match self {
            Self::Contact(_) => "contact",
            Self::Deal(_) => "deal",
        })
    }
}

pub type AssignmentAudit<'a> =
    &'a (dyn Fn(&[Uuid], &[Uuid]) -> Result<OutboxEvent, UseCaseError> + Send + Sync);

#[async_trait]
pub trait LabelRepository: Send + Sync {
    async fn list(&self, scope: Scope) -> Result<Vec<LabelUsage>, UseCaseError>;

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Label>, UseCaseError>;

    async fn register(
        &self,
        scope: Scope,
        label: &Label,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn update(
        &self,
        scope: Scope,
        before: &Label,
        after: &Label,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError>;

    async fn list_of(
        &self,
        scope: Scope,
        target: LabelTarget,
    ) -> Result<Option<Vec<Label>>, UseCaseError>;

    async fn assign(
        &self,
        scope: Scope,
        target: LabelTarget,
        add: &[Uuid],
        remove: &[Uuid],
        audit: AssignmentAudit<'_>,
    ) -> Result<(), UseCaseError>;
}
