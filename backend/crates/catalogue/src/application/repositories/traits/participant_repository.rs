use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Participant {
    pub workspace_id: Uuid,
    /// E.164. The other side reads it only by criterion 9.
    pub partner_whatsapp: String,
    pub rules_version: i16,
    pub version: i64,
}

#[async_trait]
pub trait ParticipantRepository: Send + Sync {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Participant>, UseCaseError>;
}
