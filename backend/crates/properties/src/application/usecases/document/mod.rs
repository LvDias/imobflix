pub mod clean_up;
pub mod list;
pub mod preview;
pub mod register;
pub mod remove;
pub mod reveal;

use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{Actor, Storage, UseCaseError};
use uuid::Uuid;

use super::property::PropertyDesk;
use crate::application::repositories::traits::DocumentRepository;
use crate::enterprise::entities::Document;

/// The one of the files of customers.
pub const ADDRESS_LASTS: Duration = Duration::from_secs(2 * 60);

#[derive(Clone)]
pub struct DocumentDesk {
    pub property_desk: PropertyDesk,
    pub document_repository: Arc<dyn DocumentRepository>,
    pub storage: Arc<dyn Storage>,
}

impl DocumentDesk {
    async fn document(
        &self,
        actor: &Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Document, UseCaseError> {
        self.property_desk.allow(actor, property_id).await?;
        self.find(actor.workspace_id(), property_id, id).await
    }

    /// For who already may see it.
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Document, UseCaseError> {
        let documents = self.document_repository.list(workspace_id, property_id);
        let mut documents = documents.await?.into_iter();
        documents
            .find(|document| document.record().id == id)
            .ok_or(UseCaseError::NotFound("property document"))
    }
}

/// What stays behind when it fails is left to the cleanup.
pub async fn erase_file(storage: &dyn Storage, workspace_id: Uuid, key: &str) {
    if let Err(error) = storage.delete(workspace_id, key).await {
        tracing::error!(%workspace_id, key, %error, "a file of a property was not erased, the cleanup will");
    }
}
