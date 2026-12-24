pub mod accept;
pub mod announce;
pub mod dismiss_notice;
pub mod list_accepted;

use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use crate::application::repositories::traits::TermsRepository;
use crate::enterprise::entities::{PendingTerms, TermsNotice, TermsSchedule};

#[derive(Clone)]
pub struct TermsCheck {
    pub schedule: TermsSchedule,
    pub terms_repository: Arc<dyn TermsRepository>,
}

impl TermsCheck {
    pub async fn pending(&self, user_id: Uuid) -> Result<Option<PendingTerms>, UseCaseError> {
        if self.schedule.is_empty() {
            return Ok(None);
        }
        let accepted = self.terms_repository.accepted_versions(user_id).await?;
        let today = clock::business_date(clock::now());
        Ok(self.schedule.pending(&accepted, today))
    }

    pub async fn unseen_notice(&self, user_id: Uuid) -> Result<Option<TermsNotice>, UseCaseError> {
        let today = clock::business_date(clock::now());
        if self.schedule.notices(today).next().is_none() {
            return Ok(None);
        }
        let mut known = self.terms_repository.accepted_versions(user_id).await?;
        known.extend(self.terms_repository.seen_notices(user_id).await?);
        Ok(self.schedule.unseen_notice(&known, today))
    }

    pub async fn is_outdated(&self, user_id: Uuid) -> Result<bool, UseCaseError> {
        let today = clock::business_date(clock::now());
        if !self.schedule.asks_for_acceptance(today) {
            return Ok(false);
        }
        let pending = self.pending(user_id).await?;
        Ok(pending.is_some_and(|pending| pending.is_outdated))
    }
}
