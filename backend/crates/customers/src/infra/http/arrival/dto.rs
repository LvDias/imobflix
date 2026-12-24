use serde::Serialize;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::departure::arrival_card::GetArrivalResponse;
use crate::infra::http::options::{DataBlockDto, iso_date};

#[derive(Serialize, ToSchema)]
pub struct ArrivalResponse {
    #[schema(required = true)]
    data: Option<ArrivalDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A customer who came with the broker from an agency, which is never named. It is pending until told_at and reviewed_at are both there"
)]
struct ArrivalDto {
    #[serde(with = "time::serde::rfc3339")]
    arrived_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true)]
    told_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true)]
    reviewed_at: Option<OffsetDateTime>,
    changes: Vec<ArrivalChangeDto>,
    /// Who already had the CPF or CNPJ in this account. Only with customer:document.
    #[schema(required = true)]
    same_document_as: Option<SameDocumentDto>,
    may_be_repeated: bool,
    /// The names. Empty without customer:document, even when missing_files_count is not zero.
    missing_files: Vec<String>,
    missing_files_count: usize,
    /// The documents were erased because there was no individual account until this day.
    #[serde(with = "iso_date::option")]
    #[schema(required = true)]
    documents_waited_until: Option<Date>,
    files_may_name_others: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The agency changed the block on this day. The customer has the value of the broker"
)]
struct ArrivalChangeDto {
    block: DataBlockDto,
    #[serde(with = "iso_date")]
    changed_on: Date,
}

#[derive(Serialize, ToSchema)]
struct SameDocumentDto {
    id: Uuid,
    name: String,
}

impl From<Option<GetArrivalResponse>> for ArrivalResponse {
    fn from(response: Option<GetArrivalResponse>) -> Self {
        let data = response.map(|response| {
            let card = response.card;
            let changes = card
                .changes
                .into_iter()
                .map(|(block, changed_on)| ArrivalChangeDto {
                    block: block.into(),
                    changed_on,
                })
                .collect();
            ArrivalDto {
                arrived_at: card.arrived_at,
                told_at: card.told_at,
                reviewed_at: card.reviewed_at,
                changes,
                same_document_as: card
                    .same_document
                    .map(|(id, name)| SameDocumentDto { id, name }),
                may_be_repeated: response.may_be_repeated,
                missing_files: card.missing_files,
                missing_files_count: response.missing_files_count,
                documents_waited_until: card.documents_waited_until,
                files_may_name_others: card.files_may_name_others,
            }
        });
        Self { data }
    }
}
