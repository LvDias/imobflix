use std::fmt;

use shared_kernel::{FileType, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::document::{file_name, storage_key};
use crate::enterprise::value_objects::RentalFileKind;

#[derive(Clone, PartialEq, Eq)]
pub struct RentalFileRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub kind: RentalFileKind,
    pub file_name: String,
    pub storage_key: String,
    pub file_type: FileType,
    pub size_bytes: i64,
    pub sent_by_member_id: Uuid,
    pub created_at: OffsetDateTime,
}

/// The signed contract or the inspection. It has the documents of every party in it.
#[derive(Clone, PartialEq, Eq)]
pub struct RentalFile(RentalFileRecord);

impl RentalFile {
    pub const FOLDER: &str = "property-rentals";

    /// Gives the file its key, whatever came in `storage_key`.
    pub fn new(record: RentalFileRecord) -> Result<Self, UseCaseError> {
        let file_name = file_name(record.file_name)?;
        let storage_key = storage_key(Self::FOLDER, record.id, record.file_type);
        Ok(Self(RentalFileRecord {
            file_name,
            storage_key,
            ..record
        }))
    }

    pub fn restore(record: RentalFileRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &RentalFileRecord {
        &self.0
    }
}

impl fmt::Debug for RentalFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "RentalFile({}, ..)", self.0.id)
    }
}
