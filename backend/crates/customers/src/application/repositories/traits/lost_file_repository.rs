use async_trait::async_trait;
use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{Departed, StoredFile};

/// The files of one customer who left, as the operation reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesOfWhoLeft {
    pub departed: Departed,
    /// How many were missing when they arrived. None: they still wait.
    pub arrived_without: Option<usize>,
    /// Waiting, every file of the package. Arrived, the originals still in the agency with the name of a
    /// missing one: the ids left with the package.
    pub files: Vec<FileOfWhoLeft>,
    /// The ones not ended, also before they hold.
    pub losses: Vec<Loss>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOfWhoLeft {
    pub document_id: Uuid,
    /// None: there was no file to copy, or the customer arrived.
    pub outside: Option<StoredFile>,
    /// The key in the folder of the agency.
    pub original: Option<String>,
}

/// The operation decided to go on without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    pub id: Uuid,
    /// None: of who already arrived.
    pub document_id: Option<Uuid>,
    pub files: usize,
    pub decided_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LostReason {
    /// No copy has it, not even the agency.
    Lost,
    /// The agency gave it to the broker.
    ByHand,
}

impl LostReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lost => "lost",
            Self::ByHand => "by_hand",
        }
    }
}

#[async_trait]
pub trait LostFileRepository: Send + Sync {
    /// None: nobody left, or nothing was copied yet.
    async fn read(
        &self,
        departure_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Option<FilesOfWhoLeft>, UseCaseError>;

    /// False: something changed since `seen` was read. It erases nothing.
    async fn accept(
        &self,
        seen: &FilesOfWhoLeft,
        losses: &[Loss],
        reason: LostReason,
        decided_by: &str,
    ) -> Result<bool, UseCaseError>;

    /// False: it does not exist, already ended, or the copy of the agency is gone.
    async fn undo(&self, loss_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError>;
}
