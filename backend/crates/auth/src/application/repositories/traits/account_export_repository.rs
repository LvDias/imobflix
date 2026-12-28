use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::identity::ConfirmedIdentity;
use crate::enterprise::entities::AccountExport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltExport {
    Ready {
        expires_at: OffsetDateTime,
        left_out: i64,
    },
    TooLarge,
    /// It is tried again, up to the last attempt.
    Failed,
}

#[async_trait]
pub trait AccountExportRepository: Send + Sync {
    /// The holder of an individual account that is open.
    async fn is_holder(&self, workspace_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;

    /// The last one that this person asked for in this account.
    async fn last(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<AccountExport>, UseCaseError>;

    /// Spends the identity, tells the person and ends the file of before. Refused while there is one in progress.
    async fn request(
        &self,
        export: &AccountExport,
        identity: &ConfirmedIdentity,
        audit: &OutboxEvent,
    ) -> Result<(), UseCaseError>;

    /// Spends the identity. Refused when the file ended meanwhile.
    async fn record_download(
        &self,
        export: &AccountExport,
        identity: &ConfirmedIdentity,
        audit: &OutboxEvent,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    /// The files that somebody may still open.
    async fn ready(&self, now: OffsetDateTime) -> Result<Vec<AccountExport>, UseCaseError>;

    async fn end(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError>;

    async fn claim(&self, now: OffsetDateTime) -> Result<Option<AccountExport>, UseCaseError>;

    /// Changes nothing when another attempt took it, or when the person may no longer have it.
    async fn finish(&self, export: &AccountExport, built: BuiltExport) -> Result<(), UseCaseError>;

    /// The next one that may have a file and must not: past its hour, given up, or of who may no longer have it.
    async fn next_to_remove(
        &self,
        now: OffsetDateTime,
        is_enabled: bool,
    ) -> Result<Option<AccountExport>, UseCaseError>;

    async fn removed(&self, workspace_id: Uuid, id: Uuid) -> Result<(), UseCaseError>;
}
