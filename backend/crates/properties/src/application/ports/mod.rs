#[cfg(test)]
pub mod fakes;
mod photo_preparer;
mod photo_space;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

pub use photo_preparer::{PhotoPreparer, PreparedVersion, UnreadablePhoto};
pub use photo_space::{Disk, DiskSpace, PhotoSpace, SpaceAlert, SpaceWarning};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
}

#[async_trait]
pub trait MemberDirectory: Send + Sync {
    async fn list_active(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError>;
}
