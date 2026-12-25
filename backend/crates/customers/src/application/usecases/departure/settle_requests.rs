use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Duration, OffsetDateTime};

use crate::application::ports::{MemberDirectory, RequestEmail, WaitingMailer};
use crate::application::repositories::traits::{DepartureRequestRepository, DueRequest};
use crate::application::usecases::contact_document::delete_file;

/// Then the operation is told, once a day.
const LATE_TO_TELL: Duration = Duration::days(3);

/// Tells who left of each request of a customer, applies the ones nobody answered in time, and takes
/// from the agency the copies it could not lose when the request was recorded, and from what waits who a rental
/// kept. It also ends the days in which
/// the agency still finds who asks, with or without the routine that erases the copies.
pub struct SettleCustomerRequestsUseCase {
    pub requests: Arc<dyn DepartureRequestRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub mailer: Arc<dyn WaitingMailer>,
    pub storage: Arc<dyn Storage>,
}

impl SettleCustomerRequestsUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        // The terms do not wait for the e-mails.
        if let Err(error) = self.tell(now).await {
            tracing::error!(%error, "who left was not told of the requests of customers, will retry");
        }
        for due in self.requests.due(clock::business_date(now)).await? {
            let request_id = due.request_id;
            match self.settle(due, now).await {
                Ok(storage_keys) => {
                    for key in storage_keys {
                        delete_file(self.storage.as_ref(), due.departed.workspace_id, &key).await;
                    }
                }
                Err(error) => {
                    tracing::error!(%request_id, %error, "a request of a customer who left was not applied, will retry");
                }
            }
        }
        for (departed, answer) in self.requests.kept().await? {
            if let Err(error) = self.requests.erase_kept(departed, answer, now).await {
                let departure_id = departed.departure_id;
                tracing::error!(%departure_id, %error, "a customer kept by a rental was not erased, will retry");
            }
        }
        self.requests
            .forget_documents(clock::business_date(now))
            .await
    }

    async fn settle(
        &self,
        due: DueRequest,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let people = self.members.list(due.departed.workspace_id).await?.into();
        self.requests.settle(due, &people, now).await
    }

    async fn tell(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut was_refused = false;
        for untold in self.requests.untold(clock::business_date(now)).await? {
            let request_id = untold.request_id;
            if !self.requests.claim(request_id, now).await? {
                continue;
            }
            let left = [(untold.workspace_id, untold.member_id)];
            let names = self.members.accepted_names(&left).await?;
            let email = RequestEmail {
                id: untold.email_id,
                user_id: untold.user_id,
                departure_id: untold.departure_id,
                agency_name: names.get(&untold.member_id).cloned(),
                answer_until: untold.answer_until,
                contested_before: untold.contested_before,
            };
            match self.mailer.tell_of_request(&email).await {
                Ok(()) => self.requests.told(request_id, now).await?,
                Err(error) => {
                    was_refused = true;
                    tracing::error!(%request_id, %error, "who left was not told of a request of a customer, will retry");
                }
            }
        }
        if was_refused
            && self
                .requests
                .is_someone_unreached(now - LATE_TO_TELL)
                .await?
            && let Err(error) = self
                .mailer
                .alert_of_requests(clock::business_date(now))
                .await
        {
            tracing::error!(%error, "the alert about requests of customers was not sent");
        }
        Ok(())
    }
}
