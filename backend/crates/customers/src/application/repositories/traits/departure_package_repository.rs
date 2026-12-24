use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

/// A customer who already left the agency with a broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Departed {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub contact_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartedFile {
    pub document_id: Uuid,
    pub storage_key: String,
    pub content_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCopy {
    pub id: Uuid,
    pub document_id: Uuid,
    /// None: the file no longer exists at the origin. The customer goes without it.
    pub stored: Option<StoredCopy>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCopy {
    pub storage_key: String,
    pub sha256: Vec<u8>,
}

#[async_trait]
pub trait DeparturePackageRepository: Send + Sync {
    /// Who left and has no package yet.
    async fn waiting(&self) -> Result<Vec<Departed>, UseCaseError>;

    async fn files(&self, departed: Departed) -> Result<Vec<DepartedFile>, UseCaseError>;

    /// The whole package or nothing. It reads everything again, so what was erased while the files
    /// were copied does not go. False when there is no longer anything to write.
    async fn store(
        &self,
        departed: Departed,
        copies: &[FileCopy],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError>;

    async fn departure_ids(&self) -> Result<Vec<Uuid>, UseCaseError>;

    async fn keys_in_use(
        &self,
        departure_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError>;
}
