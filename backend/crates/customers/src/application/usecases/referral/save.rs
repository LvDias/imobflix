use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::audit::referral_event;
use crate::application::repositories::traits::{ReferralRepository, ReferralToSave};
use crate::enterprise::entities::{referral_note, referral_reason};

pub struct SaveReferralUseCase {
    referral_repository: Arc<dyn ReferralRepository>,
}

impl SaveReferralUseCase {
    pub fn new(referral_repository: Arc<dyn ReferralRepository>) -> Self {
        Self {
            referral_repository,
        }
    }

    pub async fn handle(&self, actor: &Actor, request: ReferralToSave) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;

        let referral = ReferralToSave {
            note: referral_note(request.note)?,
            reason: referral_reason(request.reason)?,
            ..request
        };
        let audit = |change| referral_event(actor, change);
        self.referral_repository
            .save(actor.into(), actor.user_id(), referral, &audit)
            .await
    }
}
