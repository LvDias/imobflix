use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::referral_event;
use crate::application::repositories::traits::ReferralRepository;
use crate::enterprise::entities::required_reason;

pub struct RemoveReferralRequest {
    pub contact_id: Uuid,
    pub version: i64,
    pub reason: Option<String>,
}

pub struct RemoveReferralUseCase {
    referral_repository: Arc<dyn ReferralRepository>,
}

impl RemoveReferralUseCase {
    pub fn new(referral_repository: Arc<dyn ReferralRepository>) -> Self {
        Self {
            referral_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveReferralRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;

        let reason = required_reason(request.reason)?;
        let audit = |change| referral_event(actor, change);
        self.referral_repository
            .remove(
                actor.into(),
                actor.user_id(),
                request.contact_id,
                request.version,
                reason,
                &audit,
            )
            .await
    }
}
