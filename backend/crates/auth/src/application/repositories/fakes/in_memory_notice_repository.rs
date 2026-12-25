use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{ClaimedNotice, DepartureNames, NoticeRepository};
use crate::enterprise::entities::Notice;

#[derive(Default)]
pub struct InMemoryNoticeRepository {
    stored: Mutex<Vec<(Notice, i32, OffsetDateTime)>>,
}

impl InMemoryNoticeRepository {
    pub fn pending(&self) -> Vec<Notice> {
        let stored = self.stored.lock().unwrap();
        stored.iter().map(|(notice, _, _)| notice.clone()).collect()
    }

    pub fn make_due(&self) {
        for (_, _, next_attempt_at) in self.stored.lock().unwrap().iter_mut() {
            *next_attempt_at = OffsetDateTime::UNIX_EPOCH;
        }
    }
}

#[async_trait]
impl NoticeRepository for InMemoryNoticeRepository {
    async fn save(&self, notice: &Notice) -> Result<(), UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        stored.push((notice.clone(), 0, notice.occurred_at));
        Ok(())
    }

    async fn claim_due(&self, now: OffsetDateTime) -> Result<Option<ClaimedNotice>, UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        let due = stored.iter_mut().find(|(_, _, at)| *at <= now);
        Ok(due.map(|(notice, attempts, next_attempt_at)| {
            *attempts += 1;
            *next_attempt_at = now + Notice::retry_delay(*attempts);
            ClaimedNotice {
                notice: notice.clone(),
                attempts: *attempts,
                signs_in: true,
                names: notice.departure.map(|_| DepartureNames {
                    agency: "Imobiliária Inventada".into(),
                    who_left: "Bia Inventada".into(),
                    who_ended_it: "Ana Inventada".into(),
                }),
            }
        }))
    }

    async fn delete(&self, id: Uuid) -> Result<(), UseCaseError> {
        let mut stored = self.stored.lock().unwrap();
        stored.retain(|(notice, _, _)| notice.id != id);
        Ok(())
    }
}
