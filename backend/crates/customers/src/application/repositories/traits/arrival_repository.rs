use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::Departed;

/// A package that waits for the individual account of who left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arriving {
    pub package_id: Uuid,
    pub departed: Departed,
    pub user_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedFile {
    pub id: Uuid,
    pub storage_key: String,
    pub content_type: String,
    pub sha256: Vec<u8>,
    /// The operation goes on without it, if it is not there when it is read.
    pub is_given_up: bool,
}

/// A file already in the folder of the individual account, and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivedFile {
    pub packed_id: Uuid,
    pub document_id: Uuid,
    pub storage_key: String,
}

#[async_trait]
pub trait ArrivalRepository: Send + Sync {
    async fn waiting(&self) -> Result<Vec<Arriving>, UseCaseError>;

    /// Without the ones already missing at the origin.
    async fn files(
        &self,
        arriving: Arriving,
        now: OffsetDateTime,
    ) -> Result<Vec<PackedFile>, UseCaseError>;

    /// The whole customer or nothing, in the individual account `workspace_id`. Answers the files
    /// of the package, which nobody needs any more.
    async fn arrive(
        &self,
        arriving: Arriving,
        workspace_id: Uuid,
        files: &[ArrivedFile],
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;
}
