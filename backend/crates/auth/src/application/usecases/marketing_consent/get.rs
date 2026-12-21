use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError};

use crate::application::repositories::traits::SignUpRepository;
use crate::enterprise::entities::MarketingConsent;

pub struct GetMarketingConsentResponse {
    pub data: Option<MarketingConsent>,
}

pub struct GetMarketingConsentUseCase {
    sign_up_repository: Arc<dyn SignUpRepository>,
}

impl GetMarketingConsentUseCase {
    pub fn new(sign_up_repository: Arc<dyn SignUpRepository>) -> Self {
        Self { sign_up_repository }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
    ) -> Result<GetMarketingConsentResponse, UseCaseError> {
        Ok(GetMarketingConsentResponse {
            data: self
                .sign_up_repository
                .find_marketing_consent(user.user_id)
                .await?,
        })
    }
}
