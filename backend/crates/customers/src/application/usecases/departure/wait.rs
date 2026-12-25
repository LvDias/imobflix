use std::collections::BTreeMap;
use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::ports::{MemberDirectory, WaitingEmail, WaitingMailer};
use crate::application::repositories::traits::{Waiting, WaitingTermRepository};
use crate::application::usecases::contact_document::delete_file;
use crate::enterprise::entities::WaitingTerm;

const FIRST_HOUR: u8 = 8;

/// Tells who has no individual account that customers wait for them, and erases the documents at the
/// end of the term. The name, the contacts and the history go on waiting.
pub struct WaitForAccountsUseCase {
    pub packages: Arc<dyn WaitingTermRepository>,
    pub members: Arc<dyn MemberDirectory>,
    pub mailer: Arc<dyn WaitingMailer>,
    pub storage: Arc<dyn Storage>,
}

impl WaitForAccountsUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        if clock::business_time(now).hour() < FIRST_HOUR {
            return Ok(());
        }
        let today = clock::business_date(now);
        self.tell_everyone(today, now).await?;
        for waiting in self.packages.waiting().await? {
            if waiting.term.is_over(today) {
                self.erase(waiting, today).await;
            }
        }
        Ok(())
    }

    async fn tell_everyone(&self, today: Date, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut people: BTreeMap<Uuid, Vec<Waiting>> = BTreeMap::new();
        for waiting in self.packages.waiting().await? {
            let user_id = waiting.package.user_id;
            people.entry(user_id).or_default().push(waiting);
        }
        let mut was_refused = false;
        for (user_id, waiting) in people {
            match self.tell(user_id, &waiting, today, now).await {
                Ok(is_refused) => was_refused |= is_refused,
                Err(error) => {
                    tracing::error!(%user_id, %error, "who waits for customers was not told, will retry");
                }
            }
        }
        if !was_refused {
            return Ok(());
        }
        let people = self.packages.to_alert(today).await?;
        if people > 0 {
            match self.mailer.alert(people).await {
                Ok(()) => self.packages.provider_worked(today).await?,
                Err(error) => {
                    tracing::error!(people, %error, "the alert about who waits for customers was not sent");
                }
            }
        }
        Ok(())
    }

    /// The nearest date alone: an e-mail never warns about a customer it does not count. True when
    /// it did not go out.
    async fn tell(
        &self,
        user_id: Uuid,
        waiting: &[Waiting],
        today: Date,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let due = waiting.iter().filter_map(|waiting| {
            let days = waiting.term.due_notice(today)?;
            Some((waiting.term.last_day(today), days))
        });
        let Some((last_day, days)) = due.min() else {
            return Ok(false);
        };
        let account = self.members.individual_account_of(user_id).await?;
        if account.is_some() {
            return Ok(false);
        }
        let has_properties = self.packages.has_properties(user_id).await?;
        let Some(id) = self.packages.claim_email(user_id, today, now).await? else {
            return Ok(false);
        };
        let package_ids: Vec<Uuid> = waiting
            .iter()
            .filter(|waiting| waiting.term.last_day(today) == last_day)
            .map(|waiting| waiting.package.package_id)
            .collect();
        let email = WaitingEmail {
            id,
            user_id,
            customers: package_ids.len(),
            has_properties,
            last_day,
        };
        if let Err(error) = self.mailer.send(&email).await {
            tracing::error!(%user_id, %error, "who waits for customers was not reached, will retry");
            if WaitingTerm::is_warning(days) {
                self.packages.refused(&package_ids, today).await?;
            }
            return Ok(true);
        }
        let accepted = self
            .packages
            .accepted(id, &package_ids, days, today, now)
            .await;
        accepted.map(|()| false)
    }

    async fn erase(&self, waiting: Waiting, today: Date) {
        let package = waiting.package;
        let departure_id = package.departed.departure_id;
        match self.packages.erase_documents(package, today).await {
            // What a failure leaves in the folder is for the cleanup.
            Ok(keys) => {
                for key in keys {
                    delete_file(self.storage.as_ref(), departure_id, &key).await;
                }
            }
            Err(error) => {
                tracing::error!(%departure_id, %error, "documents that waited were not erased, will run again");
            }
        }
    }
}
