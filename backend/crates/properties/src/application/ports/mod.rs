#[cfg(test)]
pub mod fakes;
mod photo_preparer;
mod photo_space;

use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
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

/// What the property shows of an owner. Everything else is in the customer's record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerContact {
    pub id: Uuid,
    pub name: String,
    pub whatsapp: String,
    pub is_removed: bool,
}

/// Counted together with what the person reveals, and the files they open, of customers.
#[async_trait]
pub trait RevealLimit: Send + Sync {
    async fn reserve(&self, actor: &Actor) -> Result<(), UseCaseError>;
    async fn reserve_opening(&self, actor: &Actor) -> Result<(), UseCaseError>;
}

#[async_trait]
pub trait OwnerDirectory: Send + Sync {
    /// Only the ones the actor sees, by name. An anonymized or merged one is never here.
    async fn list(&self, actor: &Actor, ids: &[Uuid]) -> Result<Vec<OwnerContact>, UseCaseError>;
}
