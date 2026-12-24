use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;

use crate::application::audit::erasure_settled;
use crate::application::repositories::traits::ErasureRequestRepository;
use crate::application::usecases::contact_document::delete_file;

pub struct SettleErasuresUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub storage: Arc<dyn Storage>,
}

impl SettleErasuresUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for id in self.requests.list_due(now).await? {
            match self.requests.settle(id, now, &erasure_settled).await {
                Ok(None) => {}
                Ok(Some(settled)) => {
                    for key in &settled.erased.storage_keys {
                        delete_file(self.storage.as_ref(), settled.workspace_id, key).await;
                    }
                }
                Err(error) => {
                    tracing::error!(%id, %error, "erasure request was not applied, will run again");
                }
            }
        }
        Ok(())
    }
}
