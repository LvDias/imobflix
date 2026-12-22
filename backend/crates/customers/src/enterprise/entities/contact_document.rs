use std::fmt;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::text;
use crate::enterprise::value_objects::{DocumentKind, FileType};

const MAX_FILE_NAME: usize = 255;

#[derive(Clone, PartialEq, Eq)]
pub struct ContactDocumentData {
    pub contact_id: Option<Uuid>,
    pub deal_id: Option<Uuid>,
    pub kind: DocumentKind,
    pub file_name: String,
    pub file_type: FileType,
    pub size_bytes: i64,
    pub created_at: OffsetDateTime,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ContactDocument {
    id: Uuid,
    workspace_id: Uuid,
    storage_key: String,
    data: ContactDocumentData,
}

impl ContactDocument {
    pub const FOLDER: &str = "contact-documents";

    pub fn new(workspace_id: Uuid, data: ContactDocumentData) -> Result<Self, UseCaseError> {
        if data.contact_id.is_none() && data.deal_id.is_none() {
            return Err(UseCaseError::validation(
                "contact_id",
                "Escolha o cliente ou o negócio deste arquivo.",
            ));
        }
        let data = ContactDocumentData {
            file_name: text::required(
                "file_name",
                data.file_name,
                MAX_FILE_NAME,
                "Informe o nome do arquivo.",
            )?,
            ..data
        };
        let id = Uuid::now_v7();
        let storage_key = format!("{}/{id}.{}", Self::FOLDER, data.file_type.extension());
        Ok(Self::restore(id, workspace_id, storage_key, data))
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        storage_key: String,
        data: ContactDocumentData,
    ) -> Self {
        Self {
            id,
            workspace_id,
            storage_key,
            data,
        }
    }

    pub fn sent_at(storage_key: &str) -> Option<OffsetDateTime> {
        let (_, name) = storage_key.rsplit_once('/')?;
        let (id, _) = name.split_once('.')?;
        let (seconds, _) = Uuid::parse_str(id).ok()?.get_timestamp()?.to_unix();
        OffsetDateTime::from_unix_timestamp(i64::try_from(seconds).ok()?).ok()
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn storage_key(&self) -> &str {
        &self.storage_key
    }

    pub fn data(&self) -> &ContactDocumentData {
        &self.data
    }
}

impl fmt::Debug for ContactDocument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "ContactDocument({}, ..)", self.id)
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;

    fn data() -> ContactDocumentData {
        ContactDocumentData {
            contact_id: Some(Uuid::now_v7()),
            deal_id: None,
            kind: DocumentKind::Identity,
            file_name: " rg-inventado.pdf ".into(),
            file_type: FileType::Pdf,
            size_bytes: 8,
            created_at: clock::now(),
        }
    }

    #[test]
    fn the_name_stays_out_of_the_storage_key_and_of_the_debug_text() {
        let document = ContactDocument::new(Uuid::now_v7(), data()).unwrap();

        assert_eq!(document.data().file_name, "rg-inventado.pdf");
        let key = format!("contact-documents/{}.pdf", document.id());
        assert_eq!(document.storage_key(), key);
        assert!(!format!("{document:?}").contains("inventado"));
        let sent_at = ContactDocument::sent_at(document.storage_key()).unwrap();
        assert!((clock::now() - sent_at).abs() < Duration::MINUTE);
        assert!(ContactDocument::sent_at("contact-documents/rg.pdf").is_none());
    }

    #[test]
    fn a_file_needs_an_owner_and_a_name() {
        let ownerless = ContactDocumentData {
            contact_id: None,
            ..data()
        };
        let named = |file_name: &str| ContactDocumentData {
            file_name: file_name.into(),
            ..data()
        };
        for (data, field) in [
            (ownerless, "contact_id"),
            (named(" "), "file_name"),
            (named("a\nb.pdf"), "file_name"),
            (named(&"a".repeat(256)), "file_name"),
        ] {
            let error = ContactDocument::new(Uuid::now_v7(), data).err().unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
    }
}
