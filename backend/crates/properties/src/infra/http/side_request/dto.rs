use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::side_request::SideRequestDetails;
use crate::infra::http::options::{PropertyBelongsToDto, PropertySideRequestStatusDto};
use crate::infra::http::property::dto::PropertyAuthorDto;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenPropertySideRequestBody {
    /// The side it would go to.
    pub belongs_to: PropertyBelongsToDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListPropertySideRequestsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub property_id: Option<Uuid>,
    #[param(inline)]
    pub status: Option<PropertySideRequestStatusDto>,
    /// With true, only the open ones that who reads may accept or refuse.
    pub answerable: Option<bool>,
}

#[derive(Serialize, ToSchema)]
struct SideRequestPropertyDto {
    id: Uuid,
    #[schema(example = "IM-0017")]
    code: String,
    title: String,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "belongs_to is the side asked. captor is who captured the property when it was asked. A name is null when the person left the account. answered_by is null too while it is open, and when it was cancelled because the data of the owner was erased"
)]
pub struct PropertySideRequestDto {
    id: Uuid,
    property: SideRequestPropertyDto,
    belongs_to: PropertyBelongsToDto,
    captor: Option<PropertyAuthorDto>,
    requested_by: Option<PropertyAuthorDto>,
    status: PropertySideRequestStatusDto,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    answered_at: Option<OffsetDateTime>,
    answered_by: Option<PropertyAuthorDto>,
    can_answer: bool,
    can_cancel: bool,
}

impl From<SideRequestDetails> for PropertySideRequestDto {
    fn from(details: SideRequestDetails) -> Self {
        let (listed, author) = (details.listed, |name| PropertyAuthorDto { name });
        let request = listed.request;
        Self {
            id: request.id,
            property: SideRequestPropertyDto {
                id: request.property_id,
                code: listed.code,
                title: listed.title,
            },
            belongs_to: request.change.to.into(),
            captor: details.captor.map(author),
            requested_by: details.requested_by.map(author),
            status: request.status.into(),
            created_at: request.created_at,
            answered_at: request.answered_at,
            answered_by: details.answered_by.map(author),
            can_answer: details.can_answer,
            can_cancel: details.can_cancel,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertySideRequestResponse {
    data: PropertySideRequestDto,
}

impl From<SideRequestDetails> for PropertySideRequestResponse {
    fn from(details: SideRequestDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertySideRequestListResponse {
    data: Vec<PropertySideRequestDto>,
    meta: PageMeta,
}

impl PropertySideRequestListResponse {
    pub fn new(requests: Vec<SideRequestDetails>, meta: PageMeta) -> Self {
        Self {
            data: requests.into_iter().map(Into::into).collect(),
            meta,
        }
    }
}
