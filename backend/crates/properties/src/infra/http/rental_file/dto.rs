use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::infra::http::property::dto::PropertyAuthorDto;

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertyRentalFileKindDto {
    Contract,
    Inspection,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SendPropertyRentalFileQuery {
    kind: PropertyRentalFileKindDto,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "sent_by is null when the person left the account")]
pub struct PropertyRentalFileDto {
    id: Uuid,
    kind: PropertyRentalFileKindDto,
    file_name: String,
    content_type: &'static str,
    size_bytes: i64,
    sent_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalFileResponse {
    data: PropertyRentalFileDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "can_send and can_remove: what this person may do now. After a customer of the rental was anonymized, or the property lost the data of its owner, nothing is sent any more"
)]
pub struct PropertyRentalFileListResponse {
    data: Vec<PropertyRentalFileDto>,
    can_send: bool,
    can_remove: bool,
}
