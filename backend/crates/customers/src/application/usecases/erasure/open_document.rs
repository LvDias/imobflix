use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError};
use uuid::Uuid;

use super::authorize_manager;
use crate::application::audit::erasure_document_opened;
use crate::application::ports::Limits;
use crate::application::repositories::traits::ErasureRequestRepository;
use crate::application::usecases::contact_document::reveal::{OPENINGS_PER_PERSON, URL_LIFETIME};

pub struct OpenErasureDocumentUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub storage: Arc<dyn Storage>,
    pub limits: Arc<dyn Limits>,
}

impl OpenErasureDocumentUseCase {
    pub async fn handle(&self, actor: &Actor, id: Uuid) -> Result<String, UseCaseError> {
        authorize_manager(actor)?;
        let person = actor.user_id().to_string();
        self.limits
            .reserve(&[(OPENINGS_PER_PERSON, &person)])
            .await?;
        let audit = |change| erasure_document_opened(actor, change);
        let key = self
            .requests
            .open_attachment(actor.into(), id, &audit)
            .await?;
        self.storage
            .presigned_get(actor.workspace_id(), &key, URL_LIFETIME)
            .await
    }
}
