use shared_kernel::{Actor, UseCaseError};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{ReferralDesk, Referrer};
use crate::application::usecases::owner::READ_CUSTOMERS;
use crate::application::usecases::property::READ;
use crate::enterprise::entities::ReferralState;

pub struct GetPropertyReferralRequest {
    pub property_id: Uuid,
}

pub enum ShownReferral {
    /// The reader does not see who referred.
    Hidden,
    Whole(Box<Referral>),
}

pub struct Referral {
    pub version: i64,
    pub state: ReferralState,
    /// None when the record does not open any more.
    pub referrer_id: Option<Uuid>,
    pub referrer_name: String,
    pub is_referrer_anonymized: bool,
    pub note: Option<String>,
    pub invalid_reason: Option<String>,
    pub recorded_at: OffsetDateTime,
    /// None when that person is not in the account any more.
    pub recorded_by: Option<String>,
    pub registered_on: Option<Date>,
    pub is_old: bool,
}

pub struct GetPropertyReferralResponse {
    pub data: Option<ShownReferral>,
}

pub struct GetPropertyReferralUseCase {
    desk: ReferralDesk,
}

impl GetPropertyReferralUseCase {
    pub fn new(desk: ReferralDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPropertyReferralRequest,
    ) -> Result<GetPropertyReferralResponse, UseCaseError> {
        actor.require(READ)?;
        actor.require(READ_CUSTOMERS)?;

        let id = request.property_id;
        let property = self.desk.property_desk.find(actor, id).await?.property;
        let Some((stored, referrer)) = self.desk.read(actor, id).await? else {
            return Ok(GetPropertyReferralResponse { data: None });
        };
        let has_left = matches!(referrer, Referrer::Left);
        let is_referrer_anonymized = matches!(referrer, Referrer::Erased);
        let (referrer_id, referrer_name) = match referrer {
            Referrer::Hidden => {
                let data = Some(ShownReferral::Hidden);
                return Ok(GetPropertyReferralResponse { data });
            }
            Referrer::Seen(contact) => ((!contact.is_removed).then_some(contact.id), contact.name),
            Referrer::Erased => (None, "Pessoa removida".into()),
            Referrer::Left => (None, "Cliente que saiu da imobiliária".into()),
        };
        let mut names = self.desk.property_desk.names(actor.workspace_id()).await?;
        let state = ReferralState::of(property.record().status, stored.is_invalid);
        let referral = Referral {
            version: stored.version,
            state,
            referrer_id,
            referrer_name,
            is_referrer_anonymized,
            // Who left with a broker took their data.
            note: stored.note.filter(|_| !has_left),
            invalid_reason: stored.invalid_reason.filter(|_| !has_left),
            recorded_at: stored.recorded_at,
            recorded_by: names.remove(&stored.recorded_by_member_id),
            registered_on: stored.registered_on,
            is_old: stored.is_over_12_months && state == ReferralState::InProgress,
        };
        let data = Some(ShownReferral::Whole(Box::new(referral)));
        Ok(GetPropertyReferralResponse { data })
    }
}
