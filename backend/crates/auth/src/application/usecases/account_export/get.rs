use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::OffsetDateTime;

use super::require_holder;
use crate::application::repositories::traits::{AccountExportRepository, OwnDataRepository};
use crate::application::usecases::own_data::held_until;
use crate::enterprise::entities::AccountExport;

pub struct GetAccountExportResponse {
    /// The end of the wait after the password was recovered or the e-mail or phone changed.
    pub available_at: Option<OffsetDateTime>,
    pub last: Option<AccountExport>,
}

pub struct GetAccountExportUseCase {
    pub account_export_repository: Arc<dyn AccountExportRepository>,
    pub own_data_repository: Arc<dyn OwnDataRepository>,
}

impl GetAccountExportUseCase {
    pub async fn handle(&self, actor: &Actor) -> Result<GetAccountExportResponse, UseCaseError> {
        let exports = self.account_export_repository.as_ref();
        require_holder(actor, exports).await?;
        let (own_data, user_id) = (self.own_data_repository.as_ref(), actor.user_id());
        Ok(GetAccountExportResponse {
            available_at: held_until(own_data, user_id, clock::now()).await?,
            last: exports.last(actor.workspace_id(), user_id).await?,
        })
    }
}
