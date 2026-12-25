use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::RentalFileDesk;
use crate::application::audit::rental_file_event;
use crate::application::ports::RevealLimit;
use crate::application::usecases::document::ADDRESS_LASTS;
use crate::application::usecases::property::require_documents;

pub struct RevealRentalFileRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub id: Uuid,
}

pub struct RevealRentalFileResponse {
    pub data: String,
}

pub struct RevealRentalFileUseCase {
    desk: RentalFileDesk,
    reveal_limit: Arc<dyn RevealLimit>,
}

impl RevealRentalFileUseCase {
    pub fn new(desk: RentalFileDesk, reveal_limit: Arc<dyn RevealLimit>) -> Self {
        Self { desk, reveal_limit }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevealRentalFileRequest,
    ) -> Result<RevealRentalFileResponse, UseCaseError> {
        require_documents(actor)?;

        self.reveal_limit.reserve_opening(actor).await?;
        let ids = [request.property_id, request.rental_id, request.id];
        let file = self.desk.file(actor, ids).await?;
        let key = &file.record().storage_key;
        let url = self
            .desk
            .storage
            .presigned_get(actor.workspace_id(), key, ADDRESS_LASTS)
            .await?;
        let audit = rental_file_event(actor, AuditAction::Revealed, &file)?;
        self.desk
            .rental_file_repository
            .record_reveal(audit)
            .await?;
        Ok(RevealRentalFileResponse { data: url })
    }
}
