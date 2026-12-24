use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    pub total_bytes: u64,
    pub free_bytes: u64,
}

impl DiskSpace {
    /// The database is on the same disk.
    pub fn has_room_for(self, bytes: u64) -> bool {
        self.free_bytes.saturating_sub(bytes) >= self.total_bytes / 5
    }
}

pub trait Disk: Send + Sync {
    fn space(&self) -> Result<DiskSpace, UseCaseError>;
}

/// Originals and versions.
#[derive(Clone)]
pub struct PhotoSpace {
    pub account_bytes: i64,
    pub total_bytes: i64,
    pub disk: Arc<dyn Disk>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceWarning {
    pub used_bytes: i64,
    pub total_bytes: i64,
    pub disk: DiskSpace,
}

/// Tells who runs the server, at most once a day.
#[async_trait]
pub trait SpaceAlert: Send + Sync {
    async fn send(&self, warning: SpaceWarning) -> Result<(), UseCaseError>;
}
