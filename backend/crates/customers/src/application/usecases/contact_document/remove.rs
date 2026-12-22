use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, Storage, UseCaseError};
use uuid::Uuid;

use super::{PERMISSION, delete_file, find};
use crate::application::audit::contact_document_event;
use crate::application::repositories::traits::ContactDocumentRepository;
use crate::enterprise::entities::ContactDocument;

pub struct RemoveContactDocumentRequest {
    pub id: Uuid,
}

pub struct RemoveContactDocumentResponse {
    pub data: ContactDocument,
}

pub struct RemoveContactDocumentUseCase {
    contact_document_repository: Arc<dyn ContactDocumentRepository>,
    storage: Arc<dyn Storage>,
}

impl RemoveContactDocumentUseCase {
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
        request: RemoveContactDocumentRequest,
    ) -> Result<RemoveContactDocumentResponse, UseCaseError> {
        actor.require(PERMISSION)?;

        let workspace_id = actor.workspace_id();
        let repository = self.contact_document_repository.as_ref();
        let document = find(repository, workspace_id, request.id).await?;
        let audit = contact_document_event(actor, AuditAction::Deleted, &document)?;
        repository.remove(workspace_id, request.id, audit).await?;
        delete_file(self.storage.as_ref(), workspace_id, document.storage_key()).await;

        Ok(RemoveContactDocumentResponse { data: document })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{PDF, Scenario, scenario};
    use super::*;
    use crate::application::repositories::fakes::InMemoryContactDocumentRepository;
    use crate::test_support::actor;

    async fn remove(
        scenario: &Scenario,
        repository: &Arc<InMemoryContactDocumentRepository>,
        who: &Actor,
    ) -> Result<ContactDocument, u16> {
        let id = scenario.document.id();
        RemoveContactDocumentUseCase::new(repository.clone(), scenario.storage.clone())
            .handle(who, RemoveContactDocumentRequest { id })
            .await
            .map(|response| response.data)
            .map_err(|error| error.status().as_u16())
    }

    fn file(scenario: &Scenario) -> Option<Vec<u8>> {
        let document = &scenario.document;
        scenario
            .storage
            .get(document.workspace_id(), document.storage_key())
    }

    #[tokio::test]
    async fn a_removed_file_leaves_the_list_and_the_bucket() {
        let mut scenario = scenario().await;
        let repository = Arc::new(std::mem::take(&mut scenario.repository));
        let assistant = actor(scenario.document.workspace_id(), &["customer:write"]);
        let stranger = actor(Uuid::now_v7(), &["customer:document"]);
        for (who, status) in [(&assistant, 403), (&stranger, 404)] {
            let refused = remove(&scenario, &repository, who).await;
            assert_eq!(refused.unwrap_err(), status);
        }
        assert_eq!(file(&scenario).as_deref(), Some(PDF));

        let removed = remove(&scenario, &repository, &scenario.broker).await;

        assert_eq!(removed.unwrap(), scenario.document);
        assert!(repository.stored().is_empty());
        assert_eq!(file(&scenario), None);
        let audits = repository.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].payload["action"], "deleted");
        let again = remove(&scenario, &repository, &scenario.broker).await;
        assert_eq!(again.unwrap_err(), 404);
    }

    #[tokio::test]
    async fn a_removal_that_was_not_saved_keeps_the_file() {
        let mut scenario = scenario().await;
        scenario.repository.fails_to_write = true;
        let repository = Arc::new(std::mem::take(&mut scenario.repository));

        let failed = remove(&scenario, &repository, &scenario.broker).await;

        assert_eq!(failed.unwrap_err(), 500);
        assert_eq!(file(&scenario).as_deref(), Some(PDF));
    }
}
