use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{MadeReferral, Referral, ShownReferral};
use crate::application::usecases::referral::get::GetReferralResponse;
use crate::application::usecases::referral::list_made::ListMadeReferralsResponse;
use crate::enterprise::entities::ReferralState;

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(
    description = "Worked out from the deals of the customer that the reader sees, except invalid, which somebody marked. A deal closed before the referral was recorded does not count"
)]
pub enum ReferralStateDto {
    Received,
    InProgress,
    Succeeded,
    NotAdvanced,
    Invalid,
}

impl From<ReferralState> for ReferralStateDto {
    fn from(state: ReferralState) -> Self {
        match state {
            ReferralState::Received => Self::Received,
            ReferralState::InProgress => Self::InProgress,
            ReferralState::Succeeded => Self::Succeeded,
            ReferralState::NotAdvanced => Self::NotAdvanced,
            ReferralState::Invalid => Self::Invalid,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ReferrerDto {
    /// Null when the record does not open any more: removed, anonymized or gone with a broker. The note does not change then.
    id: Option<Uuid>,
    name: String,
}

#[derive(Serialize, ToSchema)]
struct ReferralDetailsDto {
    version: i64,
    state: ReferralStateDto,
    referrer: ReferrerDto,
    note: Option<String>,
    /// Only while the state is invalid. Null too when who referred was anonymized.
    invalid_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
    /// Null when that person is not in the account any more.
    recorded_by: Option<String>,
    /// The day the customer was registered, when it was before the one of the referral.
    #[schema(format = Date)]
    registered_on: Option<String>,
    /// In progress for more than 12 months.
    is_old: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "details is null when the reader does not see the record of who referred: only that there is a referral, which that reader cannot change"
)]
struct ReferralDto {
    details: Option<ReferralDetailsDto>,
}

#[derive(Serialize, ToSchema)]
pub struct ReferralResponse {
    data: Option<ReferralDto>,
}

fn details(referral: Referral, recorded_by: Option<String>) -> ReferralDetailsDto {
    ReferralDetailsDto {
        version: referral.version,
        state: referral.state.into(),
        referrer: ReferrerDto {
            id: referral.referrer.id,
            name: referral.referrer.name,
        },
        note: referral.note,
        invalid_reason: referral.invalid_reason,
        recorded_at: referral.recorded_at,
        recorded_by,
        registered_on: referral.registered_on.map(|day| day.to_string()),
        is_old: referral.is_old,
    }
}

impl From<GetReferralResponse> for ReferralResponse {
    fn from(response: GetReferralResponse) -> Self {
        let recorded_by = response.recorded_by;
        Self {
            data: response.data.map(|referral| ReferralDto {
                details: match referral {
                    ShownReferral::Hidden => None,
                    ShownReferral::Whole(referral) => Some(details(*referral, recorded_by)),
                },
            }),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct SaveReferralBody {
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
pub struct RemoveReferralBody {
    pub version: i64,
    #[serde(default)]
    #[schema(required = true, value_type = String, max_length = 500)]
    pub reason: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct SetReferralValidityBody {
    pub version: i64,
    pub is_valid: bool,
    /// Required to mark as not valid.
    #[schema(max_length = 500)]
    pub reason: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListMadeReferralsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
struct MadeReferralDto {
    /// Of the customer who was referred.
    contact_id: Uuid,
    name: String,
    #[serde(with = "time::serde::rfc3339")]
    recorded_at: OffsetDateTime,
    state: ReferralStateDto,
}

impl From<MadeReferral> for MadeReferralDto {
    fn from(referral: MadeReferral) -> Self {
        Self {
            contact_id: referral.contact_id,
            name: referral.name,
            recorded_at: referral.recorded_at,
            state: referral.state.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MadeReferralListResponse {
    data: Vec<MadeReferralDto>,
    /// Of every page, with the state succeeded.
    succeeded: u64,
    meta: PageMeta,
}

impl From<ListMadeReferralsResponse> for MadeReferralListResponse {
    fn from(response: ListMadeReferralsResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            succeeded: response.counts.succeeded,
            meta: response.meta,
        }
    }
}
