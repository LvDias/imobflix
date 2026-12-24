use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{ClaimedTermsEmail, TermsEmailRepository};
use crate::enterprise::entities::TermsAnnouncement;

#[derive(Default)]
pub struct InMemoryTermsEmailRepository {
    pub due: Mutex<Vec<ClaimedTermsEmail>>,
    pub sent: Mutex<Vec<Uuid>>,
}

#[async_trait]
impl TermsEmailRepository for InMemoryTermsEmailRepository {
    async fn claim(
        &self,
        _announcement: &TermsAnnouncement,
        _now: OffsetDateTime,
    ) -> Result<Option<ClaimedTermsEmail>, UseCaseError> {
        Ok(self.due.lock().unwrap().pop())
    }

    async fn mark_sent(&self, id: Uuid, _now: OffsetDateTime) -> Result<(), UseCaseError> {
        self.sent.lock().unwrap().push(id);
        Ok(())
    }
}
