use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::entities::{ConversationStatus, LinkedRecord};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordsLock {
    Held,
    Anonymized,
    Moved,
}

#[async_trait]
pub trait AssistantRecords: Send + Sync {
    /// What each record allows this person to do with a conversation linked to it.
    async fn status(
        &self,
        actor: &Actor,
        records: &[LinkedRecord],
    ) -> Result<Vec<(LinkedRecord, ConversationStatus)>, UseCaseError>;

    /// Keeps the people of these records from being anonymized until the transaction ends.
    async fn lock(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        records: &[LinkedRecord],
    ) -> Result<RecordsLock, UseCaseError>;
}
