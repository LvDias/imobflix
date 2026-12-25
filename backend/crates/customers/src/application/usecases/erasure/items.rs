use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::authorize_manager;
use crate::application::audit::erasure_items_confirmed;
use crate::application::ports::PasswordCheck;
use crate::application::repositories::traits::{
    ErasureRequestRepository, ItemsToErase, ShownToErase,
};

pub struct ConfirmErasureItemsRequest {
    pub contact_id: Uuid,
    pub shown: ShownToErase,
    pub current_password: String,
    pub ip_subject: String,
}

/// What a request about a whole customer takes of the properties.
pub struct ErasureItemsUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub passwords: Arc<dyn PasswordCheck>,
}

impl ErasureItemsUseCase {
    pub async fn read(
        &self,
        actor: &Actor,
        contact_id: Uuid,
    ) -> Result<ItemsToErase, UseCaseError> {
        authorize_manager(actor)?;
        self.requests
            .items_to_erase(actor.into(), contact_id, clock::now())
            .await
    }

    pub async fn confirm(
        &self,
        actor: &Actor,
        request: ConfirmErasureItemsRequest,
    ) -> Result<(), UseCaseError> {
        authorize_manager(actor)?;
        self.passwords
            .check(
                actor.user_id(),
                &request.current_password,
                &request.ip_subject,
            )
            .await?;
        let audit = |change, items: &ShownToErase| erasure_items_confirmed(actor, change, items);
        self.requests
            .confirm_items(
                actor.into(),
                request.contact_id,
                &request.shown,
                clock::now(),
                &audit,
            )
            .await
    }
}
