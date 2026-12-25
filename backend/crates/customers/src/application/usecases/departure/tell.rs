use std::sync::Arc;

use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use crate::application::ports::{MemberDirectory, WaitingMailer};
use crate::application::repositories::traits::DepartureNoticeRepository;

/// Tells who left that customers wait for them. It belongs to the departure, whether the term of the
/// documents is on or off.
pub struct TellWhoLeftUseCase {
    pub departures: Arc<dyn DepartureNoticeRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub mailer: Arc<dyn WaitingMailer>,
}

impl TellWhoLeftUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        for untold in self.departures.untold().await? {
            let user_id = untold.user_id;
            // The customers arrive by themselves.
            let account = self.members.individual_account_of(user_id).await?;
            if account.is_some() || !self.departures.claim(user_id, now).await? {
                continue;
            }
            let (id, customers) = (untold.email_id, untold.customers);
            let has_properties = untold.has_properties;
            let mailer = &self.mailer;
            let told = mailer.tell_who_left(id, user_id, customers, has_properties);
            match told.await {
                Ok(()) => self.departures.told(user_id, untold.last_left_at).await?,
                Err(error) => {
                    tracing::error!(%user_id, %error, "who left was not told that customers wait, will retry");
                }
            }
        }
        Ok(())
    }
}
