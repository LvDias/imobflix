use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::repositories::traits::{LimitHit, RateLimitRepository};
use crate::enterprise::value_objects::longest_wait;

type HitsBySubject = HashMap<(&'static str, String), Vec<OffsetDateTime>>;

#[derive(Default)]
pub struct InMemoryRateLimitRepository {
    hits: Mutex<HitsBySubject>,
}

#[async_trait]
impl RateLimitRepository for InMemoryRateLimitRepository {
    async fn admit_all(
        &self,
        hits: &[LimitHit],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let mut stored = self.hits.lock().unwrap();
        let mut updated = stored.clone();
        let mut refusals = Vec::new();
        let mut is_last = false;
        for hit in hits {
            let entry = updated
                .entry((hit.limit.scope, hit.subject_hash.clone()))
                .or_default();
            match hit.limit.admit(entry, now) {
                Ok(admitted) => {
                    is_last |= admitted.len() >= hit.limit.max;
                    *entry = admitted;
                }
                Err(refusal) => refusals.push(refusal),
            }
        }
        longest_wait(refusals)?;
        *stored = updated;
        Ok(is_last)
    }

    async fn admit_new(
        &self,
        total: &LimitHit,
        marks: &[LimitHit],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut stored = self.hits.lock().unwrap();
        let mut updated = stored.clone();
        let of_total = (total.limit.scope, total.subject_hash.clone());
        let mut counted = updated.remove(&of_total).unwrap_or_default();
        for mark in marks {
            let entry = updated
                .entry((mark.limit.scope, mark.subject_hash.clone()))
                .or_default();
            if let Ok(admitted) = mark.limit.admit(entry, now) {
                *entry = admitted;
                counted = total.limit.admit(&counted, now)?;
            }
        }
        updated.insert(of_total, counted);
        *stored = updated;
        Ok(())
    }

    async fn release_all(&self, hits: &[LimitHit], at: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut stored = self.hits.lock().unwrap();
        for hit in hits {
            if let Some(entry) = stored.get_mut(&(hit.limit.scope, hit.subject_hash.clone()))
                && let Some(position) = entry.iter().position(|stored| *stored == at)
            {
                entry.remove(position);
            }
        }
        Ok(())
    }
}
