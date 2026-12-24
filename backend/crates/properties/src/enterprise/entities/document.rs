use std::fmt;

use shared_kernel::{FileType, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::{DocumentKind, text};

const MAX_FILE_NAME: usize = 255;

#[derive(Clone, PartialEq, Eq)]
pub struct DocumentRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub property_id: Uuid,
    pub kind: DocumentKind,
    pub file_name: String,
    pub storage_key: String,
    pub file_type: FileType,
    pub size_bytes: i64,
    pub sent_by_member_id: Uuid,
    pub created_at: OffsetDateTime,
}

/// A file of the property: Matrícula, IPTU, Planta or Outro.
#[derive(Clone, PartialEq, Eq)]
pub struct Document(DocumentRecord);

impl Document {
    pub const FOLDER: &str = "property-documents";

    /// Gives the file its key, whatever came in `storage_key`.
    pub fn new(record: DocumentRecord) -> Result<Self, UseCaseError> {
        let file_name = file_name(record.file_name)?;
        let storage_key = storage_key(Self::FOLDER, record.id, record.file_type);
        Ok(Self(DocumentRecord {
            file_name,
            storage_key,
            ..record
        }))
    }

    pub fn restore(record: DocumentRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &DocumentRecord {
        &self.0
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Document({}, ..)", self.0.id)
    }
}

pub fn file_name(name: String) -> Result<String, UseCaseError> {
    text::required(
        "file_name",
        name,
        MAX_FILE_NAME,
        "Informe o nome do arquivo.",
    )
}

/// The key says when the file was sent, for the cleanup, and never its name.
pub fn storage_key(folder: &str, file_id: Uuid, file_type: FileType) -> String {
    format!("{folder}/{file_id}.{}", file_type.extension())
}

pub fn sent_at(storage_key: &str) -> Option<OffsetDateTime> {
    let (_, name) = storage_key.rsplit_once('/')?;
    let (id, _) = name.split_once('.')?;
    let (seconds, _) = Uuid::parse_str(id).ok()?.get_timestamp()?.to_unix();
    OffsetDateTime::from_unix_timestamp(i64::try_from(seconds).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;

    fn record(name: &str) -> DocumentRecord {
        DocumentRecord {
            id: Uuid::now_v7(),
            workspace_id: Uuid::now_v7(),
            property_id: Uuid::now_v7(),
            kind: DocumentKind::RegistryRecord,
            file_name: name.into(),
            storage_key: String::new(),
            file_type: FileType::Pdf,
            size_bytes: 8,
            sent_by_member_id: Uuid::now_v7(),
            created_at: clock::now(),
        }
    }

    #[test]
    fn the_name_stays_out_of_the_storage_key_and_of_the_debug_text() {
        let document = Document::new(record(" matricula-inventada.pdf ")).unwrap();
        let kept = document.record();
        assert_eq!(kept.file_name, "matricula-inventada.pdf");
        assert_eq!(
            kept.storage_key,
            format!("property-documents/{}.pdf", kept.id)
        );
        assert!(!format!("{document:?}").contains("inventada"));
        let sent = sent_at(&kept.storage_key).unwrap();
        assert!((clock::now() - sent).abs() < Duration::MINUTE);
        assert!(sent_at("property-documents/matricula.pdf").is_none());
    }

    #[test]
    fn a_file_needs_a_name() {
        let long = "a".repeat(256);
        for name in [" ", "a\nb.pdf", long.as_str()] {
            let error = Document::new(record(name)).err().unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some("file_name"));
        }
    }
}
