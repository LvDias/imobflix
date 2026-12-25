use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::entities::{Dashboard, Owner};

/// Every reading and change is of one owner: the dashboard of somebody else is as one that does not exist.
#[async_trait]
pub trait DashboardRepository: Send + Sync {
    /// The oldest first.
    async fn list(&self, owner: Owner) -> Result<Vec<Dashboard>, UseCaseError>;

    async fn find(&self, owner: Owner, id: Uuid) -> Result<Option<Dashboard>, UseCaseError>;

    /// `false`, and nothing is stored, when the owner already has `limit` of them.
    async fn insert(&self, dashboard: &Dashboard, limit: usize) -> Result<bool, UseCaseError>;

    /// `false`, and nothing is stored, when the stored version is not the one before.
    async fn update(&self, dashboard: &Dashboard) -> Result<bool, UseCaseError>;

    async fn delete(&self, owner: Owner, id: Uuid) -> Result<bool, UseCaseError>;

    /// Every membership that has a dashboard.
    async fn members(&self) -> Result<Vec<Uuid>, UseCaseError>;

    async fn delete_of(&self, member_ids: &[Uuid]) -> Result<u64, UseCaseError>;
}
