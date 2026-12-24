use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::TermsRepository;
use crate::enterprise::entities::TermsAcceptance;

#[derive(Default)]
pub struct InMemoryTermsRepository {
    accepted: Mutex<Vec<(Uuid, TermsAcceptance)>>,
    seen: Mutex<Vec<(Uuid, String)>>,
}

impl InMemoryTermsRepository {
    fn of_person(&self, user_id: Uuid) -> Vec<TermsAcceptance> {
        let accepted = self.accepted.lock().unwrap();
        let own = accepted.iter().filter(|(owner, _)| *owner == user_id);
        own.map(|(_, acceptance)| acceptance.clone()).collect()
    }
}

#[async_trait]
impl TermsRepository for InMemoryTermsRepository {
    async fn accepted_versions(&self, user_id: Uuid) -> Result<Vec<String>, UseCaseError> {
        let own = self.of_person(user_id).into_iter();
        Ok(own.map(|acceptance| acceptance.version).collect())
    }

    async fn record(
        &self,
        user_id: Uuid,
        version: &str,
        now: OffsetDateTime,
    ) -> Result<TermsAcceptance, UseCaseError> {
        let mut own = self.of_person(user_id).into_iter();
        if let Some(repeated) = own.find(|acceptance| acceptance.version == version) {
            return Ok(repeated);
        }
        let acceptance = TermsAcceptance {
            version: version.to_string(),
            accepted_at: now,
        };
        let mut accepted = self.accepted.lock().unwrap();
        accepted.push((user_id, acceptance.clone()));
        Ok(acceptance)
    }

    async fn seen_notices(&self, user_id: Uuid) -> Result<Vec<String>, UseCaseError> {
        let seen = self.seen.lock().unwrap();
        let own = seen.iter().filter(|(owner, _)| *owner == user_id);
        Ok(own.map(|(_, version)| version.clone()).collect())
    }

    async fn record_seen_notice(
        &self,
        user_id: Uuid,
        version: &str,
        _now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut seen = self.seen.lock().unwrap();
        seen.push((user_id, version.to_string()));
        Ok(())
    }

    async fn list(
        &self,
        user_id: Uuid,
        _page: PageRequest,
    ) -> Result<(Vec<TermsAcceptance>, u64), UseCaseError> {
        let own = self.of_person(user_id);
        let total = own.len() as u64;
        Ok((own, total))
    }
}
