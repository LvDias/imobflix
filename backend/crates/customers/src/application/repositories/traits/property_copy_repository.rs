use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

/// A property that already left the agency with its broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PropertyToCopy {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub property_id: Uuid,
    /// It waits: whether a rental in force goes with the broker was not decided.
    pub has_rental_in_force: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyFile {
    pub kind: String,
    pub of_id: Uuid,
    /// Of a version of a photo.
    pub width: Option<i32>,
    /// None: it may be of somebody who does not go, so only the line does.
    pub storage_key: Option<String>,
    pub content_type: String,
    pub size_bytes: i64,
    /// Recorded when it was sent, of the original of a photo.
    pub sha256: Option<Vec<u8>>,
    /// The operation goes on without it, when it is not there.
    pub is_given_up: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyFileCopy {
    pub id: Uuid,
    pub file: PropertyFile,
    pub storage_key: String,
    pub sha256: Vec<u8>,
    pub size_bytes: i64,
}

#[async_trait]
pub trait PropertyCopyRepository: Send + Sync {
    /// What left and has no package yet.
    async fn waiting(&self) -> Result<Vec<PropertyToCopy>, UseCaseError>;

    /// None: whoever owned it asked who left to be erased, and it does not go.
    async fn files(
        &self,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<PropertyFile>>, UseCaseError>;

    fn has_room_for(&self, bytes: i64) -> Result<bool, UseCaseError>;

    /// The whole package or nothing, without the files that were given up. It reads everything again, and is false when something changed.
    async fn store(
        &self,
        property: &PropertyToCopy,
        files: &[PropertyFileCopy],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    async fn keys_in_use(
        &self,
        departure_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError>;
}
