use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ReferralDesk;
use crate::application::audit::ReferralAudit;
use crate::application::repositories::traits::{ReferralChange, ReferralReason};
use crate::enterprise::entities::referral_reason;

pub struct RemovePropertyReferralRequest {
    pub property_id: Uuid,
    pub version: i64,
    /// Not kept when who referred was erased.
    pub reason: Option<String>,
}

pub struct RemovePropertyReferralUseCase {
    desk: ReferralDesk,
}

impl RemovePropertyReferralUseCase {
    pub fn new(desk: ReferralDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePropertyReferralRequest,
    ) -> Result<(), UseCaseError> {
        let (id, version) = (request.property_id, Some(request.version));
        let (property, current) = self.desk.open(actor, id, version).await?;
        let previous_referrer_id = current.and_then(|referral| referral.referrer_id);
        let reason = match previous_referrer_id {
            Some(referrer_id) => Some(ReferralReason {
                text: referral_reason(request.reason, "Conte o motivo.")?,
                referrer_ids: vec![referrer_id],
            }),
            None => None,
        };
        let audit = ReferralAudit {
            step: "removed",
            fields: &["referrer_id", "note"],
            previous_referrer_id,
            referrer_id: None,
        };
        let change = (ReferralChange::Remove, reason, audit);
        self.desk.save(actor, &property, version, change).await
    }
}
