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
        self.keeps_free(20, bytes)
    }

    /// After these bytes.
    pub fn keeps_free(self, percent: u64, bytes: u64) -> bool {
        self.free_bytes.saturating_sub(bytes) >= self.total_bytes / 100 * percent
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
pub enum SpaceWarning {
    Photos { used_bytes: i64, total_bytes: i64 },
    Disk(DiskSpace),
}

/// Tells who runs the server, at most once a day of each one.
#[async_trait]
pub trait SpaceAlert: Send + Sync {
    async fn send(&self, warning: SpaceWarning) -> Result<(), UseCaseError>;
}
