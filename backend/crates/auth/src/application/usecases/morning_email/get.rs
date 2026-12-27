use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};

use crate::application::repositories::traits::MorningEmailRepository;

pub struct GetMorningEmailResponse {
    pub data: bool,
}

pub struct GetMorningEmailUseCase {
    pub morning_email_repository: Arc<dyn MorningEmailRepository>,
}

impl GetMorningEmailUseCase {
    pub async fn handle(
        &self,
        user: &SignedInUser,
    ) -> Result<GetMorningEmailResponse, UseCaseError> {
        let data = self.morning_email_repository.is_on(user.user_id).await?;
        Ok(GetMorningEmailResponse { data })
    }
}
