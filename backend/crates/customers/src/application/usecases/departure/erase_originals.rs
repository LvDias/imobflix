use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use shared_kernel::{Storage, UseCaseError, clock};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::WaitingMailer;
use crate::application::repositories::traits::{CopyOutside, Departed, OriginalTermRepository};
use crate::application::usecases::contact_document::delete_file;

/// Turning it on never erases the customers of years in one run.
const MAX_IN_A_RUN: usize = 200;

/// Erases the copy of the agency 30 days after a customer left with a broker (criterion 74). It has no
/// way back: whoever cannot be found whole outside the agency stays, and the operation knows.
pub struct EraseOriginalsUseCase {
    pub originals: Arc<dyn OriginalTermRepository>,
    pub mailer: Arc<dyn WaitingMailer>,
    pub storage: Arc<dyn Storage>,
}

enum Fate {
    Erased,
    Waits,
    /// Nobody could prove that there is a copy outside.
    Incomplete,
}

impl EraseOriginalsUseCase {
    pub async fn handle(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut erased = 0;
        let mut is_someone_incomplete = false;
        for departed in self.originals.due(now).await? {
            if erased == MAX_IN_A_RUN {
                break;
            }
            let departure_id = departed.departure_id;
            match self.erase(departed, now).await {
                Ok(Fate::Erased) => erased += 1,
                Ok(Fate::Waits) => {}
                Ok(Fate::Incomplete) => {
                    is_someone_incomplete = true;
                    let contact_id = departed.contact_id;
                    tracing::error!(%departure_id, %contact_id, "the copy of the agency was kept: a file is missing outside it");
                }
                Err(error) => {
                    tracing::error!(%departure_id, %error, "the copy of the agency was not erased, will run again");
                }
            }
        }
        for of in self.originals.shared_files().await? {
            match self.originals.erase_shared_files(of, now).await {
                Ok(keys) => self.delete(of.workspace_id, &keys).await,
                Err(error) => {
                    let deal_id = of.deal_id;
                    tracing::error!(%deal_id, %error, "the files of who left were not erased, will run again");
                }
            }
        }
        self.originals.forget_answered_contests().await?;
        if is_someone_incomplete {
            let today = clock::business_date(now);
            self.mailer.alert_of_originals(today).await?;
        }
        Ok(())
    }

    async fn erase(&self, departed: Departed, now: OffsetDateTime) -> Result<Fate, UseCaseError> {
        let outside = self.originals.copy_outside(departed).await?;
        let is_whole = self.is_whole(departed.departure_id, &outside).await;
        if let Err(error) = &is_whole {
            tracing::error!(%error, "a file outside the agency could not be read");
        }
        if !is_whole.unwrap_or(false) {
            // An arrival deletes the files of the package after it reads as arrived.
            let is_the_same = self.originals.copy_outside(departed).await? == outside;
            return Ok(if is_the_same {
                Fate::Incomplete
            } else {
                Fate::Waits
            });
        }
        let Some(keys) = self.originals.erase(departed, &outside, now).await? else {
            return Ok(Fate::Waits);
        };
        self.delete(departed.workspace_id, &keys).await;
        Ok(Fate::Erased)
    }

    /// The row says that there was a file, and only the folder says that it is still the same.
    async fn is_whole(&self, folder: Uuid, outside: &CopyOutside) -> Result<bool, UseCaseError> {
        if outside.arrived_without_a_file {
            return Ok(false);
        }
        for file in &outside.files {
            let Some(file) = file else {
                return Ok(false);
            };
            let found = self.storage.read(folder, &file.storage_key).await?;
            if found.is_none_or(|bytes| digest(&SHA256, &bytes).as_ref() != file.sha256.as_slice())
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What a failure leaves in the folder is for the cleanup.
    async fn delete(&self, workspace_id: Uuid, keys: &[String]) {
        for key in keys {
            delete_file(self.storage.as_ref(), workspace_id, key).await;
        }
    }
}
