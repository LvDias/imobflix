use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{Invitation, Member, RuleAcceptance};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceptance {
    Accepted,
    NoLongerValid,
    AlreadyMember,
    RuleChanged,
}

#[async_trait]
pub trait InvitationRepository: Send + Sync {
    async fn insert(
        &self,
        invitation: &Invitation,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError>;

    async fn find_pending(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invitation>, UseCaseError>;

    async fn find_pending_in_any_workspace(
        &self,
        id: Uuid,
    ) -> Result<Option<Invitation>, UseCaseError>;

    async fn find_accepted(&self, id: Uuid) -> Result<Option<Invitation>, UseCaseError>;

    async fn list_pending(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<Invitation>, u64), UseCaseError>;

    /// Refused when `author` can no longer invite, and so is `remove`.
    async fn renew(
        &self,
        before: &Invitation,
        after: &Invitation,
        author: Uuid,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError>;

    async fn remove(
        &self,
        invitation: &Invitation,
        author: Uuid,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError>;

    async fn accept(
        &self,
        invitation: &Invitation,
        member: &Member,
        rule: Option<&RuleAcceptance>,
        session_id: Uuid,
        now: OffsetDateTime,
        event: &OutboxEvent,
    ) -> Result<Acceptance, UseCaseError>;
}
