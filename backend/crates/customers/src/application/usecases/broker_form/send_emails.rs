use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::{Duration, OffsetDateTime};

use crate::application::ports::SiteLeadMailer;
use crate::application::repositories::traits::SiteLeadNoticeRepository;

const QUIET_TIME: Duration = Duration::minutes(15);

/// At most one e-mail to each account in `QUIET_TIME`, counting the ones that failed, which are tried again after it.
pub struct SendSiteLeadEmailsUseCase {
    notices: Arc<dyn SiteLeadNoticeRepository>,
    mailer: Arc<dyn SiteLeadMailer>,
}

impl SendSiteLeadEmailsUseCase {
    pub fn new(
        notices: Arc<dyn SiteLeadNoticeRepository>,
        mailer: Arc<dyn SiteLeadMailer>,
    ) -> Self {
        Self { notices, mailer }
    }

    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for email in self.notices.claim(now - QUIET_TIME, now).await? {
            match self.mailer.send(&email).await {
                Ok(()) | Err(UseCaseError::NotFound(_)) => self.notices.told(&email).await?,
                Err(error) => {
                    let workspace_id = email.workspace_id;
                    tracing::warn!(%workspace_id, %error, "site lead e-mail was not sent, will retry");
                }
            }
        }
        Ok(())
    }
}
