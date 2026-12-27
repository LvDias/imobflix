use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::referral_event;
use crate::application::repositories::traits::ReferralRepository;
use crate::enterprise::entities::required_reason;

pub struct SetReferralValidityRequest {
    pub contact_id: Uuid,
    pub version: i64,
    pub is_valid: bool,
    pub reason: Option<String>,
}

pub struct SetReferralValidityUseCase {
    referral_repository: Arc<dyn ReferralRepository>,
}

impl SetReferralValidityUseCase {
    pub fn new(referral_repository: Arc<dyn ReferralRepository>) -> Self {
        Self {
            referral_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetReferralValidityRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;

        let invalid_reason = match request.is_valid {
            true => None,
            false => Some(required_reason(request.reason)?),
        };
        let audit = |change| referral_event(actor, change);
        self.referral_repository
            .set_validity(
                actor.into(),
                actor.user_id(),
                request.contact_id,
                request.version,
                invalid_reason,
                &audit,
            )
            .await
    }
}
