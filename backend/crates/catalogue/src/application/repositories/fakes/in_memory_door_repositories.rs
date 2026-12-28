use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{
    BlockRepository, Participant, ParticipantRepository,
};

#[derive(Default)]
pub struct InMemoryBlockRepository {
    pub blocked: Mutex<BTreeSet<Uuid>>,
}

#[async_trait]
impl BlockRepository for InMemoryBlockRepository {
    async fn blocked(&self, workspace_ids: &[Uuid]) -> Result<BTreeSet<Uuid>, UseCaseError> {
        let blocked = self.blocked.lock().unwrap();
        let asked = workspace_ids.iter().filter(|id| blocked.contains(id));
        Ok(asked.copied().collect())
    }
}

#[derive(Default)]
pub struct InMemoryParticipantRepository {
    pub participants: Mutex<Vec<Participant>>,
}

#[async_trait]
impl ParticipantRepository for InMemoryParticipantRepository {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Participant>, UseCaseError> {
        let participants = self.participants.lock().unwrap();
        let mut found = participants.iter();
        Ok(found.find(|one| one.workspace_id == workspace_id).cloned())
    }

    async fn whatsapps(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError> {
        let participants = self.participants.lock().unwrap();
        let asked = participants.iter();
        let asked = asked.filter(|one| workspace_ids.contains(&one.workspace_id));
        Ok(asked
            .map(|one| (one.workspace_id, one.partner_whatsapp.clone()))
            .collect())
    }

    async fn accepted(
        &self,
        workspace_ids: &[Uuid],
        rules_version: i16,
    ) -> Result<BTreeSet<Uuid>, UseCaseError> {
        let participants = self.participants.lock().unwrap();
        let accepted = participants.iter().filter(|one| {
            one.rules_version == rules_version && workspace_ids.contains(&one.workspace_id)
        });
        Ok(accepted.map(|one| one.workspace_id).collect())
    }

    async fn save(
        &self,
        participant: &Participant,
        _member_id: Uuid,
        _now: OffsetDateTime,
        _audit: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut participants = self.participants.lock().unwrap();
        let found = participants
            .iter()
            .position(|one| one.workspace_id == participant.workspace_id);
        let version = found.map_or(0, |at| participants[at].version);
        if version + 1 != participant.version {
            return Ok(false);
        }
        match found {
            Some(at) => participants[at] = participant.clone(),
            None => participants.push(participant.clone()),
        }
        Ok(true)
    }
}
