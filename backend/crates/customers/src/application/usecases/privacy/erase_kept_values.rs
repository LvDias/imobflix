use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::Duration;

use crate::application::repositories::traits::PrivacyRepository;

const KEPT_FOR: Duration = Duration::days(30);

pub struct EraseKeptValuesUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl EraseKeptValuesUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(&self) -> Result<(), UseCaseError> {
        self.privacy_repository
            .erase_kept_before(clock::now() - KEPT_FOR)
            .await
    }
}
