use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::enterprise::entities::Document;
use crate::infra::http::options::PropertyDocumentKindDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RegisterPropertyDocumentQuery {
    pub kind: PropertyDocumentKindDto,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyDocumentDto {
    id: Uuid,
    kind: PropertyDocumentKindDto,
    file_name: String,
    content_type: &'static str,
    size_bytes: i64,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<&Document> for PropertyDocumentDto {
    fn from(document: &Document) -> Self {
        let record = document.record();
        Self {
            id: record.id,
            kind: record.kind.into(),
            file_name: record.file_name.clone(),
            content_type: record.file_type.as_str(),
            size_bytes: record.size_bytes,
            created_at: record.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyDocumentResponse {
    pub data: PropertyDocumentDto,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyDocumentListResponse {
    pub data: Vec<PropertyDocumentDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyFileLinkDto {
    pub url: String,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyFileLinkResponse {
    pub data: PropertyFileLinkDto,
}

impl PropertyFileLinkResponse {
    pub fn new(url: String) -> Self {
        Self {
            data: PropertyFileLinkDto { url },
        }
    }
}
