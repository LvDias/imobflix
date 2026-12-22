use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::Stage;

#[async_trait]
pub trait StageRepository: Send + Sync {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError>;
}
