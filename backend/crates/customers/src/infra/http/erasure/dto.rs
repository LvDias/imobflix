use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::erasure::request::ErasureAttempt;
use crate::enterprise::entities::{DataBlock, ErasureTarget};
use crate::infra::http::options::{DataBlockDto, iso_date};

#[derive(ToSchema)]
#[schema(
    description = "Without block and document_id, the whole customer. file is the written request of the person: PDF, JPG, PNG or WebP up to 20 MB"
)]
#[allow(dead_code)]
pub struct RequestErasureBody {
    #[schema(max_length = 500)]
    reason: String,
    current_password: String,
    block: Option<DataBlockDto>,
    document_id: Option<Uuid>,
    #[schema(value_type = Option<String>, format = Binary)]
    file: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct ErasureForm {
    pub reason: String,
    pub current_password: String,
    block: Option<String>,
    document_id: Option<String>,
    pub file: Option<Vec<u8>>,
}

impl ErasureForm {
    pub fn add(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), UseCaseError> {
        if name == "file" {
            self.file = Some(bytes);
            return Ok(());
        }
        let field = match name {
            "reason" => "reason",
            "current_password" => "current_password",
            "block" | "document_id" => "target",
            _ => return Ok(()),
        };
        let text = String::from_utf8(bytes)
            .map_err(|_| UseCaseError::validation(field, "Este texto não pôde ser lido."))?;
        match name {
            "reason" => self.reason = text,
            "current_password" => self.current_password = text,
            "block" => self.block = Some(text),
            _ => self.document_id = Some(text),
        }
        Ok(())
    }

    pub fn target(&self) -> Result<ErasureTarget, UseCaseError> {
        let target = match (&self.block, &self.document_id) {
            (None, None) => Some(ErasureTarget::Contact),
            (Some(block), None) => DataBlock::parse(block).map(ErasureTarget::Block),
            (None, Some(id)) => Uuid::parse_str(id).ok().map(ErasureTarget::File),
            (Some(_), Some(_)) => None,
        };
        target.ok_or_else(|| UseCaseError::validation("target", "Escolha o que apagar."))
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ContestErasureBody {
    #[schema(max_length = 500)]
    pub reason: String,
}

#[derive(Serialize, ToSchema)]
pub struct RequestErasureResponseDto {
    data: ErasureAttemptDto,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "id when it was asked; the two dates when a closed deal keeps the data")]
struct ErasureAttemptDto {
    id: Option<Uuid>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    closed_on: Option<Date>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    allowed_on: Option<Date>,
}

impl RequestErasureResponseDto {
    pub fn new(attempt: ErasureAttempt) -> (StatusCode, Self) {
        let (status, id, closed_on, allowed_on) = match attempt {
            ErasureAttempt::Opened(id) => (StatusCode::CREATED, Some(id), None, None),
            ErasureAttempt::Retained {
                closed_on,
                allowed_on,
            } => (StatusCode::OK, None, Some(closed_on), Some(allowed_on)),
        };
        let data = ErasureAttemptDto {
            id,
            closed_on,
            allowed_on,
        };
        (status, Self { data })
    }
}
