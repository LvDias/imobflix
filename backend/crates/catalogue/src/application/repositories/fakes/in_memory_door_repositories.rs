use std::collections::BTreeSet;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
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
}
