use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use crate::enterprise::entities::NetWorth;

#[async_trait]
pub trait NetWorthRepository: Send + Sync {
    async fn net_worth(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        today: Date,
    ) -> Result<NetWorth, UseCaseError>;
}
