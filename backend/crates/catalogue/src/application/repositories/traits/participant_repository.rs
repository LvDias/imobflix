use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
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

    /// The number for partners of each of these. Only for the other side of a released request (criterion 9).
    async fn whatsapps(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError>;

    /// The ones among these that accepted this version of the rules.
    async fn accepted(
        &self,
        workspace_ids: &[Uuid],
        rules_version: i16,
    ) -> Result<BTreeSet<Uuid>, UseCaseError>;

    /// Over the version before the one of `participant`; 1 is the first. `false`: somebody saved before. Who accepted and
    /// when only change with the version of the rules.
    async fn save(
        &self,
        participant: &Participant,
        member_id: Uuid,
        now: OffsetDateTime,
        audit: &OutboxEvent,
    ) -> Result<bool, UseCaseError>;
}
