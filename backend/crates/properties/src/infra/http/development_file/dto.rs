use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::enterprise::entities::DevelopmentFile;
use crate::infra::http::options::DevelopmentFileKindDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RegisterDevelopmentFileQuery {
    pub kind: DevelopmentFileKindDto,
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentFileDto {
    id: Uuid,
    kind: DevelopmentFileKindDto,
    file_name: String,
    content_type: &'static str,
    size_bytes: i64,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<&DevelopmentFile> for DevelopmentFileDto {
    fn from(file: &DevelopmentFile) -> Self {
        let record = file.record();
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
pub struct DevelopmentFileResponse {
    pub data: DevelopmentFileDto,
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentFileListResponse {
    pub data: Vec<DevelopmentFileDto>,
}
