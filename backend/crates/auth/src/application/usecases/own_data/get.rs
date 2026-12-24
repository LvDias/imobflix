use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;

use super::held_until;
use crate::application::repositories::traits::OwnDataRepository;

pub struct GetDataCopyResponse {
    pub available_at: Option<OffsetDateTime>,
}

pub struct GetDataCopyUseCase {
    own_data_repository: Arc<dyn OwnDataRepository>,
}

impl GetDataCopyUseCase {
    pub fn new(own_data_repository: Arc<dyn OwnDataRepository>) -> Self {
        Self {
            own_data_repository,
        }
    }

    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
    ) -> Result<GetDataCopyResponse, UseCaseError> {
        let user_id = signed_in.user_id;
        let available_at =
            held_until(self.own_data_repository.as_ref(), user_id, clock::now()).await?;
        Ok(GetDataCopyResponse { available_at })
    }
}
