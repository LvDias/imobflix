use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;

use super::held_until;
use crate::application::repositories::traits::{OwnDataRepository, TwoFactorRepository};

pub struct GetDataCopyResponse {
    pub available_at: Option<OffsetDateTime>,
}

pub struct GetDataCopyUseCase {
    two_factor_repository: Arc<dyn TwoFactorRepository>,
    own_data_repository: Arc<dyn OwnDataRepository>,
}

impl GetDataCopyUseCase {
    pub fn new(
        two_factor_repository: Arc<dyn TwoFactorRepository>,
        own_data_repository: Arc<dyn OwnDataRepository>,
    ) -> Self {
        Self {
            two_factor_repository,
            own_data_repository,
        }
    }

    pub async fn handle(
        &self,
        signed_in: &SignedInUser,
    ) -> Result<GetDataCopyResponse, UseCaseError> {
        let user_id = signed_in.user_id;
        let two_factor = self.two_factor_repository.find_by_user_id(user_id).await?;
        let available_at = held_until(
            self.own_data_repository.as_ref(),
            user_id,
            two_factor.is_some_and(|two_factor| two_factor.is_enabled()),
            clock::now(),
        )
        .await?;
        Ok(GetDataCopyResponse { available_at })
    }
}
