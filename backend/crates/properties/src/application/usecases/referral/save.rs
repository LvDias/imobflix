use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ReferralDesk;
use crate::application::audit::ReferralAudit;
use crate::application::repositories::traits::{ReferralChange, ReferralReason};
use crate::enterprise::entities::{referral_note, referral_reason};

pub struct SavePropertyReferralRequest {
    pub property_id: Uuid,
    pub referrer_id: Uuid,
    pub note: Option<String>,
    /// Of the referral on the screen. None when there was none.
    pub version: Option<i64>,
    /// Required to change who referred.
    pub reason: Option<String>,
}

pub struct SavePropertyReferralUseCase {
    desk: ReferralDesk,
}

impl SavePropertyReferralUseCase {
    pub fn new(desk: ReferralDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SavePropertyReferralRequest,
    ) -> Result<(), UseCaseError> {
        let (id, version) = (request.property_id, request.version);
        let (property, current) = self.desk.open(actor, id, version).await?;
        let note = referral_note(request.note)?;
        let referrer_id = request.referrer_id;
        let previous = current.map(|referral| referral.referrer_id);
        let is_change = previous.is_some_and(|previous| previous != Some(referrer_id));
        let reason = match is_change {
            true => Some(ReferralReason {
                text: referral_reason(request.reason, "Conte o motivo da troca.")?,
                referrer_ids: previous
                    .flatten()
                    .into_iter()
                    .chain([referrer_id])
                    .collect(),
            }),
            false => None,
        };
        let audit = ReferralAudit {
            step: if previous.is_none() {
                "recorded"
            } else {
                "changed"
            },
            fields: match previous {
                Some(_) if !is_change => &["note"],
                _ => &["referrer_id", "note"],
            },
            previous_referrer_id: previous.flatten().filter(|_| is_change),
            referrer_id: Some(referrer_id),
        };
        let change = ReferralChange::Save { referrer_id, note };
        let change = (change, reason, audit);
        self.desk.save(actor, &property, version, change).await
    }
}
