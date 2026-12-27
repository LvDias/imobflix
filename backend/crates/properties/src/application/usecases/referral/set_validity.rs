use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ReferralDesk;
use crate::application::audit::ReferralAudit;
use crate::application::repositories::traits::ReferralChange;
use crate::enterprise::entities::referral_reason;

pub struct SetPropertyReferralValidityRequest {
    pub property_id: Uuid,
    pub version: i64,
    pub is_valid: bool,
    pub reason: Option<String>,
}

pub struct SetPropertyReferralValidityUseCase {
    desk: ReferralDesk,
}

impl SetPropertyReferralValidityUseCase {
    pub fn new(desk: ReferralDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetPropertyReferralValidityRequest,
    ) -> Result<(), UseCaseError> {
        let (id, version) = (request.property_id, Some(request.version));
        let (property, current) = self.desk.open(actor, id, version).await?;
        let invalid_reason = match request.is_valid {
            true => None,
            false => Some(referral_reason(request.reason, "Conte o motivo.")?),
        };
        // Another tab already did what was asked.
        let current = current.filter(|referral| referral.is_invalid == request.is_valid);
        let current = current.ok_or_else(|| UseCaseError::Conflict("referral".into()))?;
        let audit = ReferralAudit {
            step: if request.is_valid {
                "marked_valid"
            } else {
                "marked_not_valid"
            },
            fields: &["is_valid"],
            previous_referrer_id: None,
            referrer_id: current.referrer_id,
        };
        let change = (ReferralChange::SetValidity(invalid_reason), None, audit);
        self.desk.save(actor, &property, version, change).await
    }
}
