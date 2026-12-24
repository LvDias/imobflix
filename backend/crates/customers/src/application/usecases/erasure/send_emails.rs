use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::ports::OwnerNoticeMailer;
use crate::application::repositories::traits::ErasureRequestRepository;

pub struct SendErasureEmailsUseCase {
    pub requests: Arc<dyn ErasureRequestRepository>,
    pub mailer: Arc<dyn OwnerNoticeMailer>,
}

impl SendErasureEmailsUseCase {
    /// At any hour: the days to contest are already running.
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        while let Some(email) = self.requests.claim_email(now).await? {
            match self.mailer.send_erasure(&email).await {
                Ok(()) | Err(UseCaseError::NotFound(_)) => {
                    self.requests.email_sent(&email.to, now).await?;
                }
                Err(error) => {
                    tracing::warn!(id = %email.to.id, %error, "erasure e-mail was not sent, will retry");
                }
            }
        }
        Ok(())
    }
}
