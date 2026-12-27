use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::OffsetDateTime;

use crate::application::ports::{MemberDirectory, WaitingMailer};
use crate::application::repositories::traits::DepartureNoticeRepository;

/// Tells who left that customers wait for them. It belongs to the departure, whether the term of the
/// documents is on or off. Only while it is on does the e-mail say a date.
pub struct TellWhoLeftUseCase {
    pub departures: Arc<dyn DepartureNoticeRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub mailer: Arc<dyn WaitingMailer>,
    pub has_waiting_term: bool,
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
            let last_day = match self.has_waiting_term {
                true => {
                    let today = clock::business_date(now);
                    let terms = self.departures.terms_of(user_id).await?;
                    let running = terms.iter().filter(|term| !term.is_over(today));
                    running.map(|term| term.last_day(today)).min()
                }
                false => None,
            };
            let (id, customers) = (untold.email_id, untold.customers);
            let has_properties = untold.has_properties;
            let mailer = &self.mailer;
            let told = mailer.tell_who_left(id, user_id, customers, has_properties, last_day);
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
