use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::OwnSection;

/// Sections of the copy of the own data that another module keeps, already with the words of the page.
#[async_trait]
pub trait OwnRecords: Send + Sync {
    /// Only what the person has something in.
    async fn of(&self, user_id: Uuid) -> Result<Vec<OwnSection>, UseCaseError>;
}
