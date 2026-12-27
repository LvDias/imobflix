use std::fmt;

use shared_kernel::{FileType, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::document::{file_name, storage_key};
use crate::enterprise::value_objects::DevelopmentFileKind;

#[derive(Clone, PartialEq, Eq)]
pub struct DevelopmentFileRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub development_id: Uuid,
    pub kind: DevelopmentFileKind,
    pub file_name: String,
    pub storage_key: String,
    pub file_type: FileType,
    pub size_bytes: i64,
    pub sent_by_member_id: Uuid,
    pub created_at: OffsetDateTime,
}

/// What the developer sent: the book, the price list in PDF, the specifications.
#[derive(Clone, PartialEq, Eq)]
pub struct DevelopmentFile(DevelopmentFileRecord);

impl DevelopmentFile {
    pub const FOLDER: &str = "development-files";

    /// Gives the file its key, whatever came in `storage_key`.
    pub fn new(record: DevelopmentFileRecord) -> Result<Self, UseCaseError> {
        let file_name = file_name(record.file_name)?;
        let storage_key = storage_key(Self::FOLDER, record.id, record.file_type);
        Ok(Self(DevelopmentFileRecord {
            file_name,
            storage_key,
            ..record
        }))
    }

    pub fn restore(record: DevelopmentFileRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &DevelopmentFileRecord {
        &self.0
    }
}

impl fmt::Debug for DevelopmentFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "DevelopmentFile({}, ..)", self.0.id)
    }
}
