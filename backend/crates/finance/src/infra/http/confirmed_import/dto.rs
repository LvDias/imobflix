use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::statement_import::get_confirmed::{
    ConfirmedImportDetails, EntryToUndo,
};
use crate::application::usecases::statement_import::list_confirmed::{
    ListConfirmedImportsRequest, ListConfirmedImportsResponse,
};
use crate::application::usecases::statement_import::undo::UndoStatementImportResponse;
use crate::enterprise::entities::{ConfirmedImport, PreviousEntry};
use crate::infra::http::dto::{UndoObstacleDto, business_date};
use crate::infra::http::entry_dto::EntryReferenceDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListConfirmedImportsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

impl ListConfirmedImportsQuery {
    pub fn request(self, book_id: Uuid) -> Result<ListConfirmedImportsRequest, UseCaseError> {
        Ok(ListConfirmedImportsRequest {
            book_id,
            page: PageRequest::new(self.page, self.per_page)?,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "entries is how many the import created, and settled_entries how many it only settled. undone_at is null while it was not undone"
)]
struct ConfirmedImportDto {
    id: Uuid,
    account: EntryReferenceDto,
    #[serde(with = "time::serde::rfc3339")]
    confirmed_at: OffsetDateTime,
    entries: usize,
    settled_entries: usize,
    #[serde(with = "time::serde::rfc3339::option")]
    undone_at: Option<OffsetDateTime>,
}

impl From<(ConfirmedImport, String)> for ConfirmedImportDto {
    fn from((import, account): (ConfirmedImport, String)) -> Self {
        Self {
            id: import.id,
            account: EntryReferenceDto {
                id: import.account_id,
                name: account,
            },
            confirmed_at: import.confirmed_at,
            entries: import.created,
            settled_entries: import.settled,
            undone_at: import.undone_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ConfirmedImportListResponse {
    data: Vec<ConfirmedImportDto>,
    meta: PageMeta,
}

impl From<ListConfirmedImportsResponse> for ConfirmedImportListResponse {
    fn from(response: ListConfirmedImportsResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ConfirmedImportResponse {
    data: ConfirmedImportDto,
}

impl From<UndoStatementImportResponse> for ConfirmedImportResponse {
    fn from(response: UndoStatementImportResponse) -> Self {
        Self {
            data: (response.data, response.account).into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What the entry goes back to, with Aguardando. account is the name, null when it had none"
)]
struct PreviousEntryDto {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    amount: i64,
    account: Option<String>,
}

impl From<(PreviousEntry, Option<String>)> for PreviousEntryDto {
    fn from((previous, account): (PreviousEntry, Option<String>)) -> Self {
        Self {
            date: previous.date,
            amount: previous.amount.cents(),
            account,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The entry as it is now. amount is in cents, always positive: brings_money_in says if the money came in. goes_back_to is null for an entry that the import created, which is cancelled. blocked_by says why the import cannot be undone, and is null when this entry does not stop it"
)]
struct ImportedEntryDto {
    id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    description: String,
    amount: i64,
    brings_money_in: bool,
    goes_back_to: Option<PreviousEntryDto>,
    blocked_by: Option<UndoObstacleDto>,
}

impl From<EntryToUndo> for ImportedEntryDto {
    fn from(one: EntryToUndo) -> Self {
        let entry = one.details.entry;
        let data = entry.data();
        Self {
            id: entry.id(),
            date: data.date,
            description: data.description.clone(),
            amount: data.amount.cents(),
            brings_money_in: entry.group().brings_money_in(),
            goes_back_to: one.previous.map(Into::into),
            blocked_by: one.obstacle.map(Into::into),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ConfirmedImportDetailsDto {
    #[serde(flatten)]
    import: ConfirmedImportDto,
    items: Vec<ImportedEntryDto>,
}

#[derive(Serialize, ToSchema)]
pub struct ConfirmedImportDetailsResponse {
    data: ConfirmedImportDetailsDto,
}

impl From<ConfirmedImportDetails> for ConfirmedImportDetailsResponse {
    fn from(details: ConfirmedImportDetails) -> Self {
        Self {
            data: ConfirmedImportDetailsDto {
                import: (details.import, details.account).into(),
                items: details.entries.into_iter().map(Into::into).collect(),
            },
        }
    }
}
