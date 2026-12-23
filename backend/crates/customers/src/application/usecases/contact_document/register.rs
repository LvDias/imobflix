use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, Storage, UseCaseError, clock};
use uuid::Uuid;

use super::PERMISSION;
use crate::application::audit::contact_document_event;
use crate::application::repositories::traits::ContactDocumentRepository;
use crate::enterprise::entities::{ContactDocument, ContactDocumentData};
use crate::enterprise::value_objects::{DocumentKind, UploadedFile};

pub struct RegisterContactDocumentRequest {
    pub contact_id: Option<Uuid>,
    pub deal_id: Option<Uuid>,
    pub kind: DocumentKind,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

pub struct RegisterContactDocumentResponse {
    pub data: ContactDocument,
}

pub struct RegisterContactDocumentUseCase {
    contact_document_repository: Arc<dyn ContactDocumentRepository>,
    storage: Arc<dyn Storage>,
}

impl RegisterContactDocumentUseCase {
    pub fn new(
        contact_document_repository: Arc<dyn ContactDocumentRepository>,
        storage: Arc<dyn Storage>,
    ) -> Self {
        Self {
            contact_document_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterContactDocumentRequest,
    ) -> Result<RegisterContactDocumentResponse, UseCaseError> {
        actor.require(PERMISSION)?;

        let file = UploadedFile::parse(request.bytes)?;
        let file_type = file.file_type();
        let size_bytes = i64::try_from(file.size()).map_err(|_| UploadedFile::too_large())?;
        let document = ContactDocument::new(
            actor.workspace_id(),
            ContactDocumentData {
                contact_id: request.contact_id,
                deal_id: request.deal_id,
                kind: request.kind,
                file_name: request.file_name,
                file_type,
                size_bytes,
                created_at: clock::now(),
            },
        )?;
        let audit = contact_document_event(actor, AuditAction::Created, &document)?;

        self.contact_document_repository
            .check_room(actor.into(), &document)
            .await?;
        self.storage
            .put(
                actor.workspace_id(),
                document.storage_key(),
                file.into_bytes(),
                file_type.as_str(),
            )
            .await?;
        self.contact_document_repository
            .register(actor.into(), &document, audit)
            .await?;

        Ok(RegisterContactDocumentResponse { data: document })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::test_support::{PDF, Scenario, document, scenario};
    use super::*;
    use crate::application::repositories::fakes::InMemoryContactDocumentRepository;
    use crate::test_support::actor;

    async fn send(
        scenario: &Scenario,
        repository: &Arc<InMemoryContactDocumentRepository>,
        who: &Actor,
        bytes: &[u8],
    ) -> Result<ContactDocument, u16> {
        RegisterContactDocumentUseCase::new(repository.clone(), scenario.storage.clone())
            .handle(
                who,
                RegisterContactDocumentRequest {
                    contact_id: scenario.document.data().contact_id,
                    deal_id: None,
                    kind: DocumentKind::ProofOfIncome,
                    file_name: "renda-inventada.html".into(),
                    bytes: bytes.to_vec(),
                },
            )
            .await
            .map(|response| response.data)
            .map_err(|error| error.status().as_u16())
    }

    async fn files(scenario: &Scenario) -> usize {
        let workspace_id = scenario.document.workspace_id();
        let listed = scenario.storage.list(workspace_id, ContactDocument::FOLDER);
        listed.await.unwrap().len()
    }

    #[tokio::test]
    async fn stores_the_file_with_the_type_of_its_content_and_audits_without_its_name() {
        let mut scenario = scenario().await;
        let repository = Arc::new(std::mem::take(&mut scenario.repository));

        let sent = send(&scenario, &repository, &scenario.broker, PDF)
            .await
            .unwrap();

        let workspace_id = scenario.document.workspace_id();
        let key = sent.storage_key();
        assert_eq!(
            scenario.storage.get(workspace_id, key).as_deref(),
            Some(PDF)
        );
        assert_eq!(
            scenario.storage.content_type(workspace_id, key).as_deref(),
            Some("application/pdf")
        );
        assert_eq!(sent.data().size_bytes, PDF.len() as i64);
        assert!(repository.stored().contains(&sent));
        let audits = repository.audits();
        assert_eq!(audits[0].payload["entity"], "contact_document");
        assert_eq!(audits[0].payload["entity_id"], json!(sent.id()));
        assert_eq!(
            audits[0].payload["changes"],
            json!({ "kind": "proof_of_income", "contact_id": sent.data().contact_id })
        );
    }

    #[tokio::test]
    async fn a_refused_file_never_reaches_the_bucket() {
        let mut scenario = scenario().await;
        let workspace_id = scenario.document.workspace_id();
        let contact_id = scenario.document.data().contact_id.unwrap();
        let mut full = std::mem::take(&mut scenario.repository);
        for _ in 0..48 {
            full = full.with(document(workspace_id, contact_id));
        }
        let repository = Arc::new(full);
        let assistant = actor(workspace_id, &["customer:read", "customer:write"]);
        let stranger = actor(Uuid::now_v7(), &["customer:document"]);

        for (who, bytes, status) in [
            (&assistant, PDF, 403),
            (&stranger, PDF, 404),
            (&scenario.broker, b"<html>".as_slice(), 422),
        ] {
            let refused = send(&scenario, &repository, who, bytes).await;
            assert_eq!(refused.unwrap_err(), status);
        }
        let last = send(&scenario, &repository, &scenario.broker, PDF).await;
        assert!(last.is_ok());
        let over = send(&scenario, &repository, &scenario.broker, PDF).await;
        assert_eq!(over.unwrap_err(), 422);
        assert_eq!(files(&scenario).await, 2);
        assert_eq!(repository.audits().len(), 1);
    }

    #[tokio::test]
    async fn a_file_that_was_not_saved_is_left_to_the_cleanup() {
        let mut scenario = scenario().await;
        scenario.repository.fails_to_write = true;
        let repository = Arc::new(std::mem::take(&mut scenario.repository));

        let failed = send(&scenario, &repository, &scenario.broker, PDF).await;

        assert_eq!(failed.unwrap_err(), 500);
        assert_eq!(repository.stored().len(), 1);
        assert_eq!(files(&scenario).await, 2);
    }
}
