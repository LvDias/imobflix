use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::repositories::traits::ReferredProperty;
use crate::application::usecases::referral::get::{
    GetPropertyReferralResponse, Referral, ShownReferral,
};
use crate::application::usecases::referral::list_properties::ListReferredPropertiesResponse;
use crate::enterprise::entities::ReferralState;

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(
    description = "From the status of the property: succeeded when it is sold or rented, not_advanced when it is off the market. invalid is what somebody marked"
)]
enum PropertyReferralStateDto {
    InProgress,
    Succeeded,
    NotAdvanced,
    Invalid,
}

impl From<ReferralState> for PropertyReferralStateDto {
    fn from(state: ReferralState) -> Self {
        match state {
            ReferralState::InProgress => Self::InProgress,
            ReferralState::Succeeded => Self::Succeeded,
            ReferralState::NotAdvanced => Self::NotAdvanced,
            ReferralState::Invalid => Self::Invalid,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PropertyReferrerDto {
    /// Null when the record does not open any more: removed, anonymized or gone with a broker. The note does not change then.
    id: Option<Uuid>,
    name: String,
    /// Then removing the referral takes no reason.
    is_anonymized: bool,
}

#[derive(Serialize, ToSchema)]
struct PropertyReferralDetailsDto {
    version: i64,
    state: PropertyReferralStateDto,
    referrer: PropertyReferrerDto,
    note: Option<String>,
    /// Only while the state is invalid. Null too when who referred was anonymized.
    invalid_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
    /// Null when that person is not in the account any more.
    recorded_by: Option<String>,
    /// The day the property was registered, when it was before the one of the referral.
    #[schema(format = Date)]
    registered_on: Option<String>,
    /// In progress for more than 12 months.
    is_old: bool,
}

impl From<Referral> for PropertyReferralDetailsDto {
    fn from(referral: Referral) -> Self {
        Self {
            version: referral.version,
            state: referral.state.into(),
            referrer: PropertyReferrerDto {
                id: referral.referrer_id,
                name: referral.referrer_name,
                is_anonymized: referral.is_referrer_anonymized,
            },
            note: referral.note,
            invalid_reason: referral.invalid_reason,
            recorded_at: referral.recorded_at,
            recorded_by: referral.recorded_by,
            registered_on: referral.registered_on.map(|day| day.to_string()),
            is_old: referral.is_old,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "details is null when the reader does not see the record of who referred: only that there is a referral, which that reader cannot change"
)]
struct PropertyReferralDto {
    details: Option<PropertyReferralDetailsDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyReferralResponse {
    data: Option<PropertyReferralDto>,
}

impl From<GetPropertyReferralResponse> for PropertyReferralResponse {
    fn from(response: GetPropertyReferralResponse) -> Self {
        Self {
            data: response.data.map(|referral| PropertyReferralDto {
                details: match referral {
                    ShownReferral::Hidden => None,
                    ShownReferral::Whole(referral) => Some((*referral).into()),
                },
            }),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct SavePropertyReferralBody {
    pub referrer_id: Uuid,
    #[schema(max_length = 500)]
    pub note: Option<String>,
    /// Of the referral on the screen. Null when there was none.
    pub version: Option<i64>,
    /// Required to change who referred. It is erased with the note.
    #[schema(max_length = 500)]
    pub reason: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct RemovePropertyReferralBody {
    pub version: i64,
    /// Required, but when who referred was anonymized: then it is not kept.
    #[schema(max_length = 500)]
    pub reason: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct SetPropertyReferralValidityBody {
    pub version: i64,
    pub is_valid: bool,
    /// Required to mark as not valid.
    #[schema(max_length = 500)]
    pub reason: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct ReferredPropertyDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
    state: PropertyReferralStateDto,
}

impl From<ReferredProperty> for ReferredPropertyDto {
    fn from(property: ReferredProperty) -> Self {
        Self {
            property_id: property.id,
            code: property.code,
            title: property.title,
            recorded_at: property.recorded_at,
            state: property.state.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ReferredPropertyListResponse {
    data: Vec<ReferredPropertyDto>,
    /// Of every page, with the state succeeded.
    succeeded: u64,
    meta: PageMeta,
}

impl From<ListReferredPropertiesResponse> for ReferredPropertyListResponse {
    fn from(response: ListReferredPropertiesResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            succeeded: response.succeeded,
            meta: response.meta,
        }
    }
}
