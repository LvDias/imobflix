use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::{Duration, OffsetDateTime};

use crate::application::ports::{OwnerNoticeEmail, OwnerNoticeMailer};
use crate::application::repositories::traits::OwnerNoticeRepository;

const FIRST_HOUR: u8 = 8;
const EMAIL_RETENTION: Duration = Duration::days(30);

pub struct SendOwnerNoticeEmailsUseCase {
    notices: Arc<dyn OwnerNoticeRepository>,
    mailer: Arc<dyn OwnerNoticeMailer>,
}

impl SendOwnerNoticeEmailsUseCase {
    pub fn new(
        notices: Arc<dyn OwnerNoticeRepository>,
        mailer: Arc<dyn OwnerNoticeMailer>,
    ) -> Self {
        Self { notices, mailer }
    }

    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let today = clock::business_date(now);
        self.notices.clear_emails(today - EMAIL_RETENTION).await?;
        if clock::business_time(now).hour() < FIRST_HOUR {
            return Ok(());
        }
        for reader in self.notices.waiting_for_email().await? {
            let Some(id) = self.notices.claim_email(reader, today, now).await? else {
                continue;
            };
            let email = OwnerNoticeEmail {
                id,
                workspace_id: reader.workspace_id,
                member_id: reader.member_id,
            };
            match self.mailer.send(&email).await {
                Ok(()) | Err(UseCaseError::NotFound(_)) => {
                    self.notices.email_sent(reader, id, today, now).await?;
                }
                Err(error) => {
                    tracing::warn!(%id, %error, "owner notice was not sent, will retry");
                }
            }
        }
        Ok(())
    }
}
