use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use time::OffsetDateTime;

use crate::application::audit::erasure_settled;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::ErasureRequestRepository;
use crate::application::usecases::contact_document::delete_file;

pub struct SettleErasuresUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub storage: Arc<dyn Storage>,
}

impl SettleErasuresUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for due in self.requests.list_due(now).await? {
            let id = due.id;
            let people = self.members.list(due.workspace_id).await?.into();
            let settled = self.requests.settle(id, &people, now, &erasure_settled);
            match settled.await {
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
