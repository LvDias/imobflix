use std::sync::Arc;

use shared_kernel::{Actor, InMemoryStorage, Storage, clock};
use uuid::Uuid;

use crate::application::repositories::fakes::InMemoryContactDocumentRepository;
use crate::enterprise::entities::{ContactDocument, ContactDocumentData};
use crate::enterprise::value_objects::{DocumentKind, FileType};
use crate::test_support::actor;

pub const PDF: &[u8] = b"%PDF-1.7 inventado";

pub struct Scenario {
    pub repository: InMemoryContactDocumentRepository,
    pub storage: Arc<InMemoryStorage>,
    pub document: ContactDocument,
    pub broker: Actor,
}

pub fn document(workspace_id: Uuid, contact_id: Uuid) -> ContactDocument {
    let data = ContactDocumentData {
        contact_id: Some(contact_id),
        deal_id: None,
        kind: DocumentKind::Identity,
        file_name: "rg-inventado.pdf".into(),
        file_type: FileType::Pdf,
        size_bytes: PDF.len() as i64,
        created_at: clock::now(),
    };
    ContactDocument::new(workspace_id, data).unwrap()
}

pub async fn scenario() -> Scenario {
    let [workspace_id, contact_id] = [Uuid::now_v7(), Uuid::now_v7()];
    let document = document(workspace_id, contact_id);
    let storage = Arc::new(InMemoryStorage::default());
    storage
        .put(
            workspace_id,
            document.storage_key(),
            PDF.to_vec(),
            "application/pdf",
        )
        .await
        .unwrap();
    let repository = InMemoryContactDocumentRepository {
        contacts: vec![(workspace_id, contact_id)],
        ..InMemoryContactDocumentRepository::default()
    };
    Scenario {
        repository: repository.with(document.clone()),
        storage,
        document,
        broker: actor(workspace_id, &["customer:document"]),
    }
}
