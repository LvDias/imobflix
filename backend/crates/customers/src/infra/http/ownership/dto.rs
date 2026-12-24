use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::OwnershipReview;
use crate::application::usecases::ownership::list_requests::OwnershipRequestView;
use crate::infra::http::options::{DataBlockDto, OwnershipDto, RequestStatusDto};

#[derive(Deserialize, ToSchema)]
pub struct AssignContactBody {
    pub version: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    pub assignee_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub struct RestoreContactDataBody {
    pub version: i64,
    pub block: DataBlockDto,
}

#[derive(Serialize, ToSchema)]
pub struct ContactVersionResponse {
    data: ContactVersionDto,
}

#[derive(Serialize, ToSchema)]
struct ContactVersionDto {
    id: Uuid,
    version: i64,
}

impl ContactVersionResponse {
    pub fn new(id: Uuid, version: i64) -> Self {
        Self {
            data: ContactVersionDto { id, version },
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "is_repeated is what the list showed. If it is no longer so, the contact comes back to the list"
)]
pub struct ReviewOwnershipBody {
    pub is_repeated: bool,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListOwnershipReviewsQuery {
    /// Id of the member who brought the contacts.
    pub owner_id: Option<Uuid>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct OwnershipReviewListResponse {
    data: Vec<OwnershipReviewDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "owner_id is the member who says they brought the contact. older_contact_id: a contact the agency already had, with the same CPF, CNPJ or WhatsApp"
)]
struct OwnershipReviewDto {
    contact_id: Uuid,
    name: String,
    owner_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    registered_at: OffsetDateTime,
    is_repeated: bool,
    older_contact_id: Option<Uuid>,
}

impl OwnershipReviewListResponse {
    pub fn new(reviews: Vec<OwnershipReview>, meta: PageMeta) -> Self {
        let data = reviews
            .into_iter()
            .map(|review| OwnershipReviewDto {
                contact_id: review.contact_id,
                name: review.name,
                owner_id: review.owner_member_id,
                registered_at: review.registered_at,
                is_repeated: review.older_contact_id.is_some(),
                older_contact_id: review.older_contact_id,
            })
            .collect();
        Self { data, meta }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "version is the one of the contact on the screen where the person accepted")]
pub struct AcceptOwnershipBody {
    pub version: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct RequestOwnershipBody {
    #[schema(max_length = 500)]
    pub reason: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct CreatedOwnershipRequestResponse {
    data: CreatedOwnershipRequestDto,
}

#[derive(Serialize, ToSchema)]
struct CreatedOwnershipRequestDto {
    id: Uuid,
}

impl CreatedOwnershipRequestResponse {
    pub fn new(id: Uuid) -> Self {
        Self {
            data: CreatedOwnershipRequestDto { id },
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListOwnershipRequestsQuery {
    #[param(inline)]
    pub status: Option<RequestStatusDto>,
    /// true: only the open ones this person may answer.
    pub answerable: Option<bool>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct OwnershipRequestListResponse {
    data: Vec<OwnershipRequestDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The ids are of members. broker_id is the broker on one of the sides; to is who the contact would be of. contact_name and reason are null when the reader no longer sees the contact. answered_by_id is null in a cancelled request when it lost its sense by itself"
)]
struct OwnershipRequestDto {
    id: Uuid,
    contact_id: Uuid,
    contact_name: Option<String>,
    to: OwnershipDto,
    broker_id: Uuid,
    requested_by_id: Uuid,
    reason: Option<String>,
    status: RequestStatusDto,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    answered_at: Option<OffsetDateTime>,
    answered_by_id: Option<Uuid>,
    can_answer: bool,
    can_cancel: bool,
}

impl OwnershipRequestListResponse {
    pub fn new(requests: Vec<OwnershipRequestView>, meta: PageMeta) -> Self {
        let data = requests
            .into_iter()
            .map(|view| {
                let request = view.listed.request;
                OwnershipRequestDto {
                    id: request.id,
                    contact_id: request.contact_id,
                    contact_name: view.listed.contact_name,
                    to: request.change.to.into(),
                    broker_id: request.change.broker_member_id,
                    requested_by_id: request.change.requested_by,
                    reason: request.reason,
                    status: request.status.into(),
                    created_at: request.created_at,
                    answered_at: request.answered_at,
                    answered_by_id: request.answered_by,
                    can_answer: view.can_answer,
                    can_cancel: view.can_cancel,
                }
            })
            .collect();
        Self { data, meta }
    }
}
