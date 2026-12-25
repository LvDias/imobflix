use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::Departed;

/// What there is of a customer outside the agency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyOutside {
    /// The files that wait.
    pub files: Vec<FileOutside>,
    /// They arrived without a file, and nobody decided to go on without it.
    pub arrived_without_a_file: bool,
    /// They arrived without them, and someone decided that not even the agency has them. The keys there: one
    /// that opens is the last copy.
    pub lost_originals: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOutside {
    /// None: there was no file to copy.
    pub stored: Option<StoredFile>,
    /// The operation goes on without it, if it is not there when it is read.
    pub is_given_up: bool,
    /// The same as in `lost_originals`, of who still waits.
    pub lost_original: Option<String>,
}

/// A file that names nobody and that someone decided that nobody has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostSharedFile {
    pub document_id: Uuid,
    pub storage_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFile {
    pub storage_key: String,
    pub sha256: Vec<u8>,
}

/// A deal where everyone left, with a file that names nobody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedFiles {
    pub workspace_id: Uuid,
    pub deal_id: Uuid,
}

/// The copy of the agency of who left with a broker (criterion 74). Nothing here tells the agency
/// whether they arrived.
#[async_trait]
pub trait OriginalTermRepository: Send + Sync {
    /// The first who left first. Who was asked to be erased is not here: the request decides.
    async fn due(&self, now: OffsetDateTime) -> Result<Vec<Departed>, UseCaseError>;

    /// Who is an owner, gave an authorization or is in a rental, also of a removed property, stays until the
    /// properties have a rule of their own.
    async fn is_in_a_property(&self, departed: Departed) -> Result<bool, UseCaseError>;

    async fn copy_outside(
        &self,
        departed: Departed,
        now: OffsetDateTime,
    ) -> Result<CopyOutside, UseCaseError>;

    /// None: something changed since `due`, a closed deal or a property keeps it, or `checked` is not what is outside
    /// any more. Answers the files to delete.
    async fn erase(
        &self,
        departed: Departed,
        checked: &CopyOutside,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<String>>, UseCaseError>;

    async fn shared_files(&self) -> Result<Vec<SharedFiles>, UseCaseError>;

    async fn lost_shared_files(
        &self,
        of: SharedFiles,
        now: OffsetDateTime,
    ) -> Result<Vec<LostSharedFile>, UseCaseError>;

    /// The ones that everyone they were going with already received, lost, or goes on without. Of the ones in
    /// `lost_shared_files`, only `gone`, which the folder does not have. Answers the files to delete.
    async fn erase_shared_files(
        &self,
        of: SharedFiles,
        gone: &[Uuid],
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError>;

    /// The reasons of contests about these customers, once answered.
    async fn forget_answered_contests(&self) -> Result<(), UseCaseError>;
}
