use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::TermsAnnouncement;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedTermsEmail {
    pub id: Uuid,
    pub to: String,
}

#[async_trait]
pub trait TermsEmailRepository: Send + Sync {
    async fn claim(
        &self,
        announcement: &TermsAnnouncement,
        now: OffsetDateTime,
    ) -> Result<Option<ClaimedTermsEmail>, UseCaseError>;

    async fn mark_sent(&self, id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError>;
}
