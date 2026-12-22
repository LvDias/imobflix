use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::PERMISSION;
use crate::application::repositories::traits::{ContactDocumentRepository, DocumentOwner};
use crate::enterprise::entities::ContactDocument;

pub struct ListContactDocumentsRequest {
    pub owner: DocumentOwner,
}

pub struct ListContactDocumentsResponse {
    pub data: Vec<ContactDocument>,
}

pub struct ListContactDocumentsUseCase {
    contact_document_repository: Arc<dyn ContactDocumentRepository>,
}

impl ListContactDocumentsUseCase {
    pub fn new(contact_document_repository: Arc<dyn ContactDocumentRepository>) -> Self {
        Self {
            contact_document_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListContactDocumentsRequest,
    ) -> Result<ListContactDocumentsResponse, UseCaseError> {
        actor.require(PERMISSION)?;

        let data = self
            .contact_document_repository
            .list(actor.workspace_id(), request.owner)
            .await?;

        Ok(ListContactDocumentsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::super::test_support::scenario;
    use super::*;
    use crate::test_support::actor;

    #[tokio::test]
    async fn only_who_sees_documents_of_the_workspace_lists_them() {
        let scenario = scenario().await;
        let workspace_id = scenario.document.workspace_id();
        let contact_id = scenario.document.data().contact_id.unwrap();
        let use_case = ListContactDocumentsUseCase::new(Arc::new(scenario.repository));
        let list = async |who: &Actor| {
            let owner = DocumentOwner::Contact(contact_id);
            use_case
                .handle(who, ListContactDocumentsRequest { owner })
                .await
                .map(|response| response.data)
                .map_err(|error| error.status().as_u16())
        };

        assert_eq!(
            list(&scenario.broker).await.unwrap(),
            std::slice::from_ref(&scenario.document)
        );
        let stranger = actor(Uuid::now_v7(), &["customer:document"]);
        assert_eq!(list(&stranger).await.unwrap(), []);
        let assistant = actor(workspace_id, &["customer:read", "customer:write"]);
        assert_eq!(list(&assistant).await.unwrap_err(), 403);
    }
}
