use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::ReconciliationTotal;
use crate::application::usecases::reconciliation::get::{
    Counterpart, GetReconciliationRequest, GetReconciliationResponse, ReconciledEntry,
};
use crate::enterprise::value_objects::EntryGroup;
use crate::infra::http::entry_dto::{EntryDto, EntryReferenceDto};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReconciliationQuery {
    company_book: Uuid,
    personal_book: Uuid,
    #[param(minimum = 1900, maximum = 2199)]
    year: i32,
    #[serde(default)]
    paired: bool,
    page: Option<u32>,
    per_page: Option<u32>,
}

impl TryFrom<ReconciliationQuery> for GetReconciliationRequest {
    type Error = UseCaseError;

    fn try_from(query: ReconciliationQuery) -> Result<Self, Self::Error> {
        Ok(Self {
            company_book_id: query.company_book,
            personal_book_id: query.personal_book,
            year: query.year,
            is_paired: query.paired,
            page: PageRequest::new(query.page, query.per_page)?,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The entry in the other book. transfer_id and transfer_version undo the pair or open the transfer"
)]
struct ReconciliationCounterpartDto {
    transfer_id: Uuid,
    transfer_version: String,
    book: EntryReferenceDto,
    entry: EntryDto,
}

impl From<Counterpart> for ReconciliationCounterpartDto {
    fn from(counterpart: Counterpart) -> Self {
        Self {
            transfer_id: counterpart.transfer_id,
            transfer_version: counterpart.transfer_version,
            book: EntryReferenceDto {
                id: counterpart.book.id(),
                name: counterpart.book.name().into(),
            },
            entry: counterpart.entry.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "entry is of the company. counterpart is null without a pair, and also when the pair is in a book this person cannot open: then entry.has_hidden_side is true. suggestions are of the personal book, nearest date first, and only for what has no pair"
)]
struct ReconciledEntryDto {
    entry: EntryDto,
    counterpart: Option<ReconciliationCounterpartDto>,
    suggestions: Vec<EntryDto>,
}

impl From<ReconciledEntry> for ReconciledEntryDto {
    fn from(item: ReconciledEntry) -> Self {
        Self {
            entry: item.entry.into(),
            counterpart: item.counterpart.map(Into::into),
            suggestions: item.suggestions.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ReconciliationTotalDto {
    total: i64,
    paired: i64,
    unpaired: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Of the whole year, in cents and always positive; the two counts are of entries. What is cancelled is not in it"
)]
struct ReconciliationTotalsDto {
    withdrawal: ReconciliationTotalDto,
    contribution: ReconciliationTotalDto,
    paired_count: u64,
    unpaired_count: u64,
}

impl From<&[ReconciliationTotal]> for ReconciliationTotalsDto {
    fn from(totals: &[ReconciliationTotal]) -> Self {
        let of = |group: EntryGroup| {
            let cents = |is_paired: bool| -> i64 {
                let part = totals
                    .iter()
                    .filter(|total| total.group == group && total.is_paired == is_paired);
                part.map(|total| total.cents).sum()
            };
            ReconciliationTotalDto {
                total: cents(true) + cents(false),
                paired: cents(true),
                unpaired: cents(false),
            }
        };
        let count = |is_paired: bool| -> u64 {
            let part = totals.iter().filter(|total| total.is_paired == is_paired);
            part.map(|total| total.count).sum()
        };
        Self {
            withdrawal: of(EntryGroup::Withdrawal),
            contribution: of(EntryGroup::Contribution),
            paired_count: count(true),
            unpaired_count: count(false),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ReconciliationResponse {
    data: Vec<ReconciledEntryDto>,
    meta: PageMeta,
    totals: ReconciliationTotalsDto,
}

impl From<GetReconciliationResponse> for ReconciliationResponse {
    fn from(response: GetReconciliationResponse) -> Self {
        Self {
            totals: response.totals.as_slice().into(),
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}
