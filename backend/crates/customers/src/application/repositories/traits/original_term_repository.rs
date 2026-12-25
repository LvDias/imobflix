use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{Departed, PropertyToCopy};

/// What there is of a customer, or of a property, outside the agency.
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

/// The properties whose term is over and that have no copy outside. They stay until there is a rule for them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeptOriginals {
    /// The broker had removed it before leaving.
    pub removed: i64,
    /// Emptied, with somebody still in an ended rental of it.
    pub emptied: i64,
    /// With all its data, and no copy outside: it was never made, or it was erased.
    pub whole: i64,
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

    /// The properties that left, the first one first, by the same term and also without an account on the other side.
    /// An open request about somebody in one does not hold it: it would keep who asked for longer than who did not.
    async fn properties_due(
        &self,
        now: OffsetDateTime,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError>;

    async fn property_outside(
        &self,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<CopyOutside, UseCaseError>;

    /// None: something changed since `properties_due`, or `checked` is not what is outside any more. The package is
    /// not touched. Answers the files to delete.
    async fn erase_property(
        &self,
        property: &PropertyToCopy,
        checked: &CopyOutside,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<String>>, UseCaseError>;

    async fn kept_properties(&self, now: OffsetDateTime) -> Result<KeptOriginals, UseCaseError>;

    /// Who is an owner, gave an authorization or is in a rental, also of a removed property. The term of the property
    /// comes first, and takes them out of it.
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
