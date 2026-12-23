use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::OwnershipReview;
use crate::infra::http::options::DataBlockDto;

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
