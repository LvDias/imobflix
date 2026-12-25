use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::OwnDashboard;

/// Another module keeps them, and the copy of the own data has them too.
#[async_trait]
pub trait OwnDashboards: Send + Sync {
    async fn of(&self, user_id: Uuid) -> Result<Vec<OwnDashboard>, UseCaseError>;
}
