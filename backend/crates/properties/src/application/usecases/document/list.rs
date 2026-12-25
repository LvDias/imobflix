use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::DocumentDesk;
use crate::application::usecases::property::require_documents;
use crate::enterprise::entities::Document;

pub struct ListDocumentsRequest {
    pub property_id: Uuid,
}

pub struct ListDocumentsResponse {
    pub data: Vec<Document>,
}

pub struct ListDocumentsUseCase {
    desk: DocumentDesk,
}

impl ListDocumentsUseCase {
    pub fn new(desk: DocumentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDocumentsRequest,
    ) -> Result<ListDocumentsResponse, UseCaseError> {
        require_documents(actor)?;

        let property_desk = &self.desk.property_desk;
        property_desk.allow(actor, request.property_id).await?;
        let repository = &self.desk.document_repository;
        let data = repository
            .list(actor.workspace_id(), request.property_id)
            .await?;
        Ok(ListDocumentsResponse { data })
    }
}
