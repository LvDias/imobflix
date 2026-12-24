use std::collections::BTreeMap;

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
    ) -> Result<BTreeMap<LinkedRecord, ConversationStatus>, UseCaseError>;

    async fn has_personal_book(&self, actor: &Actor) -> Result<bool, UseCaseError>;

    /// Keeps the people of these records from being anonymized until the transaction ends.
    async fn lock(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        records: &[LinkedRecord],
    ) -> Result<RecordsLock, UseCaseError>;
}

#[cfg(test)]
pub struct FixedRecords(pub BTreeMap<Uuid, ConversationStatus>);

#[cfg(test)]
#[async_trait]
impl AssistantRecords for FixedRecords {
    async fn status(
        &self,
        _: &Actor,
        records: &[LinkedRecord],
    ) -> Result<BTreeMap<LinkedRecord, ConversationStatus>, UseCaseError> {
        let answer = |record: &LinkedRecord| Some((*record, *self.0.get(&record.id)?));
        Ok(records.iter().filter_map(answer).collect())
    }

    async fn has_personal_book(&self, _: &Actor) -> Result<bool, UseCaseError> {
        Ok(true)
    }

    async fn lock(
        &self,
        _: &mut PgConnection,
        _: Uuid,
        _: &[LinkedRecord],
    ) -> Result<RecordsLock, UseCaseError> {
        Ok(RecordsLock::Held)
    }
}
