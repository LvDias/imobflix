use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::ports::PreparedVersion;
use crate::enterprise::entities::Photo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoAlbum {
    pub version: i64,
    pub photos: Vec<Photo>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Registered {
    New,
    Repeated(Uuid),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recorded {
    Saved,
    /// The property takes no photos now, or somebody else already recorded them.
    Ignored,
    /// Nothing points to the files any more.
    PhotoGone,
}

#[async_trait]
pub trait PhotoRepository: Send + Sync {
    async fn album(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<PhotoAlbum, UseCaseError>;
    async fn check_room(&self, photo: &Photo) -> Result<Registered, UseCaseError>;
    async fn register(&self, photo: &Photo, audit: OutboxEvent)
    -> Result<Registered, UseCaseError>;
    /// Any account: only the job that prepares photos calls it. Gives how many times it was taken.
    async fn take_next(&self) -> Result<Option<(Photo, i16)>, UseCaseError>;
    async fn record_versions(
        &self,
        photo: &Photo,
        versions: &[PreparedVersion],
    ) -> Result<Recorded, UseCaseError>;
    async fn record_failure(&self, photo: &Photo) -> Result<(), UseCaseError>;
}
