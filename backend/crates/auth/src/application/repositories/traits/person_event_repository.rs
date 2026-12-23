use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::PersonEvent;

#[async_trait]
pub trait PersonEventRepository: Send + Sync {
    async fn list(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PersonEvent>, u64), UseCaseError>;
}
