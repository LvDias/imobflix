use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::rental_file::list::ListRentalFilesResponse;
use crate::application::usecases::rental_file::send::SendRentalFileResponse;
use crate::enterprise::entities::RentalFile;
use crate::infra::http::options::PropertyRentalFileKindDto;
use crate::infra::http::property::dto::PropertyAuthorDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SendPropertyRentalFileQuery {
    pub kind: PropertyRentalFileKindDto,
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

impl From<(RentalFile, Option<String>)> for PropertyRentalFileDto {
    fn from((file, name): (RentalFile, Option<String>)) -> Self {
        let record = file.record();
        Self {
            id: record.id,
            kind: record.kind.into(),
            file_name: record.file_name.clone(),
            content_type: record.file_type.as_str(),
            size_bytes: record.size_bytes,
            sent_by: name.map(|name| PropertyAuthorDto { name }),
            created_at: record.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalFileResponse {
    data: PropertyRentalFileDto,
}

impl From<SendRentalFileResponse> for PropertyRentalFileResponse {
    fn from(sent: SendRentalFileResponse) -> Self {
        Self {
            data: (sent.data, sent.sent_by).into(),
        }
    }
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

impl From<ListRentalFilesResponse> for PropertyRentalFileListResponse {
    fn from(listed: ListRentalFilesResponse) -> Self {
        Self {
            data: listed.data.into_iter().map(Into::into).collect(),
            can_send: listed.can_send,
            can_remove: listed.can_remove,
        }
    }
}
