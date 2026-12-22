use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::entities::Notice;

pub struct ClaimedNotice {
    pub notice: Notice,
    pub attempts: i32,
}

#[async_trait]
pub trait NoticeRepository: Send + Sync {
    async fn save(&self, notice: &Notice) -> Result<(), UseCaseError>;

    async fn claim_due(&self, now: OffsetDateTime) -> Result<Option<ClaimedNotice>, UseCaseError>;

    async fn delete(&self, id: Uuid) -> Result<(), UseCaseError>;
}
