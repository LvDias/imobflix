use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::{ActiveAccount, Session};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rotation {
    Rotated(Session),
    JustReplaced(Session),
    Reused(Session),
    Refused,
}

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn start(
        &self,
        session: &Session,
        refresh_token_hash: &str,
        checked_password_hash: &str,
        event: Option<&OutboxEvent>,
    ) -> Result<bool, UseCaseError>;

    async fn rotate(
        &self,
        presented_hash: &str,
        next_hash: &str,
        now: OffsetDateTime,
    ) -> Result<Rotation, UseCaseError>;

    async fn find_by_refresh_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<SignedInUser>, UseCaseError>;

    async fn active_account(
        &self,
        user: &SignedInUser,
        now: OffsetDateTime,
    ) -> Result<Option<ActiveAccount>, UseCaseError>;

    async fn switch_workspace(
        &self,
        user: &SignedInUser,
        workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    async fn list_active(
        &self,
        user_id: Uuid,
        current_id: Uuid,
        page: PageRequest,
        now: OffsetDateTime,
    ) -> Result<(Vec<Session>, u64), UseCaseError>;

    async fn end(
        &self,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
        event: Option<&OutboxEvent>,
    ) -> Result<Option<Session>, UseCaseError>;

    async fn end_all(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
        event: Option<&OutboxEvent>,
    ) -> Result<(), UseCaseError>;
}
