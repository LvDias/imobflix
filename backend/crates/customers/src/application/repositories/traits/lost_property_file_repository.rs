use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::LostReason;

/// Of a property that left with its broker. A photo has one for the original and one for each version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPropertyFile {
    pub kind: String,
    pub file_id: Uuid,
    pub width: Option<i32>,
    /// The key and the hash in the package. None: it has no package yet.
    pub outside: Option<(String, Vec<u8>)>,
    /// The key in the folder of the agency, and the hash of when it was sent, of a photo.
    pub original: Option<(String, Option<Vec<u8>>)>,
}

/// The operation decided to go on without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyLoss {
    pub id: Uuid,
    pub file_id: Uuid,
    pub decided_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesOfProperty {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub property_id: Uuid,
    /// With a package, only what still waits in it.
    pub files: Vec<StoredPropertyFile>,
    /// The ones not ended, also before they hold.
    pub losses: Vec<PropertyLoss>,
}

#[async_trait]
pub trait LostPropertyFileRepository: Send + Sync {
    /// None: the property did not leave in this departure.
    async fn read(
        &self,
        departure_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<FilesOfProperty>, UseCaseError>;

    /// False: something changed since `seen` was read. It erases nothing.
    async fn accept(
        &self,
        seen: &FilesOfProperty,
        losses: &[PropertyLoss],
        reason: LostReason,
        decided_by: &str,
    ) -> Result<bool, UseCaseError>;

    /// False: it does not exist, or it ended.
    async fn undo(&self, loss_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError>;
}
