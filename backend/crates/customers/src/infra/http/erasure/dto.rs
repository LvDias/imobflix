use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::erasure::list::ErasureView;
use crate::application::usecases::erasure::request::ErasureAttempt;
use crate::enterprise::entities::{DataBlock, ErasureTarget};
use crate::infra::http::options::{DataBlockDto, DocumentKindDto, ErasureStatusDto, iso_date};

#[derive(ToSchema)]
#[schema(
    description = "Without block and document_id, the whole customer. block is never name, whatsapp or email. file is the written request of the person: PDF, JPG, PNG or WebP up to 20 MB"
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

#[derive(ToSchema)]
#[schema(
    description = "file is the written request of the person: PDF, JPG, PNG or WebP up to 20 MB. current_password only after contest_until (attach_needs_password)"
)]
#[allow(dead_code)]
pub struct AttachErasureBody {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
    current_password: Option<String>,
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
            // Ignored, a misspelled item would ask for the whole customer.
            _ => return Err(UseCaseError::validation("target", "Escolha o que apagar.")),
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
            (Some(block), None) => DataBlock::parse(block)
                .filter(|block| !block.always_goes())
                .map(ErasureTarget::Block),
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
    /// Whether the page said that the written request was attached. 409 conflict when that changed: contesting no longer stops it.
    pub is_attached: bool,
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

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListErasuresQuery {
    #[param(inline)]
    pub status: Option<ErasureStatusDto>,
    pub contact_id: Option<Uuid>,
    /// What waits for the reader: they can still contest, or have to attach the document.
    pub answerable: Option<bool>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct ErasureListResponse {
    data: Vec<ErasureDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The ids of people are of members. Without block and document_id, the whole customer. closed_by_id: who cancelled; null when the system did, because the customer was erased another way. contact_name, both reasons, closed_by_id and document_kind are null when the reader does not see the customer now. The last day of each term still counts. retained_until: a deal closed meanwhile keeps the data, and the request waits for that day"
)]
struct ErasureDto {
    id: Uuid,
    contact_id: Uuid,
    contact_name: Option<String>,
    /// The customer has no page anymore: show the name without a link.
    is_contact_removed: bool,
    block: Option<DataBlockDto>,
    document_id: Option<Uuid>,
    status: ErasureStatusDto,
    broker_id: Uuid,
    requested_by_id: Uuid,
    reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(serialize_with = "iso_date::serialize")]
    #[schema(value_type = String, format = Date)]
    contest_until: Date,
    #[serde(with = "time::serde::rfc3339::option")]
    contested_at: Option<OffsetDateTime>,
    contest_reason: Option<String>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    attach_until: Option<Date>,
    #[serde(with = "time::serde::rfc3339::option")]
    attached_at: Option<OffsetDateTime>,
    attached_by_id: Option<Uuid>,
    #[serde(serialize_with = "iso_date::option::serialize")]
    #[schema(value_type = Option<String>, format = Date)]
    retained_until: Option<Date>,
    #[serde(with = "time::serde::rfc3339::option")]
    closed_at: Option<OffsetDateTime>,
    closed_by_id: Option<Uuid>,
    document_kind: Option<DocumentKindDto>,
    can_contest: bool,
    can_attach: bool,
    /// Attaching now erases soon after, so it takes current_password.
    attach_needs_password: bool,
    can_cancel: bool,
    can_open_document: bool,
}

impl ErasureListResponse {
    pub fn new(erasures: Vec<ErasureView>, meta: PageMeta) -> Self {
        let data = erasures
            .into_iter()
            .map(|view| {
                let listed = view.listed;
                let (block, document_id) = match listed.target {
                    ErasureTarget::Contact => (None, None),
                    ErasureTarget::Block(block) => (Some(block.into()), None),
                    ErasureTarget::File(id) => (None, Some(id)),
                };
                ErasureDto {
                    id: listed.id,
                    contact_id: listed.contact_id,
                    contact_name: listed.contact_name,
                    is_contact_removed: listed.is_contact_removed,
                    block,
                    document_id,
                    status: listed.status.into(),
                    broker_id: listed.broker_member_id,
                    requested_by_id: listed.requested_by,
                    reason: listed.reason,
                    created_at: listed.created_at,
                    contest_until: listed.terms.contest_until,
                    contested_at: listed.contested_at,
                    contest_reason: listed.contest_reason,
                    attach_until: listed.terms.attach_until,
                    attached_at: listed.attached_at,
                    attached_by_id: listed.attached_by,
                    retained_until: listed.retained_until,
                    closed_at: listed.closed_at,
                    closed_by_id: listed.closed_by,
                    document_kind: listed.document_kind.map(Into::into),
                    can_contest: view.can_contest,
                    can_attach: view.can_attach,
                    attach_needs_password: view.attaching_takes_the_password,
                    can_cancel: view.can_cancel,
                    can_open_document: view.can_open_document,
                }
            })
            .collect();
        Self { data, meta }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ErasureDocumentResponse {
    data: ErasureDocumentDto,
}

#[derive(Serialize, ToSchema)]
struct ErasureDocumentDto {
    url: String,
}

impl ErasureDocumentResponse {
    pub fn new(url: String) -> Self {
        Self {
            data: ErasureDocumentDto { url },
        }
    }
}
