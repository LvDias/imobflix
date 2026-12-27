use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::rental_fee::RentalFeeDetails;
use crate::application::usecases::rental_fee::answer::RentalFeeAnswer;
use crate::application::usecases::rental_fee::confirm::ConfirmRentalFeeRequest;
use crate::application::usecases::rental_fee::list::{
    ListRentalFeesRequest, ListRentalFeesResponse,
};
use crate::enterprise::value_objects::{Amount, RentalFeeStatus};
use crate::infra::http::dto::{RentalFeeKindDto, RentalFeeStatusDto, business_date};
use crate::infra::http::entry_dto::EntryReferenceDto;

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum RentalFeeViewDto {
    ToReview,
    Issues,
    Confirmed,
    Discarded,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListRentalFeesQuery {
    #[param(inline)]
    view: RentalFeeViewDto,
    page: Option<u32>,
    per_page: Option<u32>,
}

impl ListRentalFeesQuery {
    pub fn request(self) -> Result<ListRentalFeesRequest, UseCaseError> {
        Ok(ListRentalFeesRequest {
            status: match self.view {
                RentalFeeViewDto::ToReview => RentalFeeStatus::ToReview,
                RentalFeeViewDto::Issues => RentalFeeStatus::Issue,
                RentalFeeViewDto::Confirmed => RentalFeeStatus::Confirmed,
                RentalFeeViewDto::Discarded => RentalFeeStatus::Discarded,
            },
            page: PageRequest::new(self.page, self.per_page)?,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What one record of the months of a rental earned for the broker. Never the rent, a customer or an address. Amounts in cents. amount is what it is worth now, 0 when the record was removed; confirmed_amount is what it was worth when the person answered. status: to_review, discarded, confirmed, issue (confirmed, and amount is another one now) or cancelled (worth nothing before any answer, and in no view). kind, property_code, month and happened_on are null when the rental does not exist any more. book is null in a confirmed one when the person said that the money was already in the finance. entry_on is the day of its entry, null when there is none in the book"
)]
struct RentalFeeDto {
    id: Uuid,
    status: RentalFeeStatusDto,
    kind: Option<RentalFeeKindDto>,
    #[schema(example = "IM-0042")]
    property_code: Option<String>,
    #[schema(example = "2027-01")]
    month: Option<String>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    happened_on: Option<Date>,
    amount: i64,
    confirmed_amount: Option<i64>,
    book: Option<EntryReferenceDto>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    entry_on: Option<Date>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    reviewed_on: Option<Date>,
}

impl From<RentalFeeDetails> for RentalFeeDto {
    fn from(details: RentalFeeDetails) -> Self {
        let record = details.fee.record();
        let earned = details.earned.as_ref();
        Self {
            id: record.id,
            status: record.status.into(),
            kind: earned.map(|earned| earned.kind.into()),
            property_code: earned.map(|earned| earned.property_code.clone()),
            month: earned.map(|earned| {
                let month = u8::from(earned.month.month());
                format!("{:04}-{month:02}", earned.month.year())
            }),
            happened_on: earned.map(|earned| earned.happened_on),
            amount: earned.map_or(0, |earned| earned.amount_cents),
            confirmed_amount: record.amount_cents,
            book: details.book.map(|book| EntryReferenceDto {
                id: book.id(),
                name: book.name().into(),
            }),
            entry_on: details.entry_on,
            reviewed_on: record.reviewed_at.map(clock::business_date),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct RentalFeeResponse {
    data: RentalFeeDto,
}

impl From<RentalFeeDetails> for RentalFeeResponse {
    fn from(details: RentalFeeDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct RentalFeeCountsDto {
    to_review: u64,
    issues: u64,
}

#[derive(Serialize, ToSchema)]
pub struct RentalFeeListResponse {
    data: Vec<RentalFeeDto>,
    meta: PageMeta,
    counts: RentalFeeCountsDto,
}

impl From<ListRentalFeesResponse> for RentalFeeListResponse {
    fn from(response: ListRentalFeesResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
            counts: RentalFeeCountsDto {
                to_review: response.to_review,
                issues: response.issues,
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "amount is the one the person saw: when the fee is another one by now, nothing is saved. date is the day the money came in, never after today"
)]
pub struct ConfirmRentalFeeBody {
    book: Uuid,
    category: Uuid,
    /// The account of the book where the money is, if the person chose one.
    account: Option<Uuid>,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    /// After the answer 409 with the code `similar_income`, the id that came in it, when the person said that it is other money. If another one is the nearest by then, the answer is 409 again.
    similar_income_id: Option<Uuid>,
}

impl ConfirmRentalFeeBody {
    pub fn request(
        self,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ConfirmRentalFeeRequest, UseCaseError> {
        Ok(ConfirmRentalFeeRequest {
            id,
            book_id: self.book,
            category_id: self.category,
            account_id: self.account,
            date: self.date,
            amount: Amount::new("amount", self.amount)?,
            similar_income_id: self.similar_income_id,
            now,
        })
    }
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum RentalFeeAnswerDto {
    Discarded,
    ToReview,
    AlreadyRecorded,
    Resolved,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "discarded: it does not enter the finance. to_review: a discarded one waits again, or a confirmed one that has no entry in the book. already_recorded: the money is already in the finance, and nothing is created. resolved: the person already corrected the book. The last two need amount, the one the person saw"
)]
pub struct AnswerRentalFeeBody {
    answer: RentalFeeAnswerDto,
    #[schema(minimum = 0, maximum = 99_999_999_999_i64)]
    amount: Option<i64>,
}

impl AnswerRentalFeeBody {
    pub fn answer(self) -> Result<RentalFeeAnswer, UseCaseError> {
        let seen = || {
            let needed = || UseCaseError::validation("amount", "Preencha este campo.");
            self.amount.ok_or_else(needed)
        };
        match self.answer {
            RentalFeeAnswerDto::AlreadyRecorded => Ok(RentalFeeAnswer::AlreadyRecorded(seen()?)),
            RentalFeeAnswerDto::Resolved => Ok(RentalFeeAnswer::Resolved(seen()?)),
            _ if self.amount.is_some() => Err(UseCaseError::validation(
                "amount",
                "O valor não faz parte desta resposta.",
            )),
            RentalFeeAnswerDto::Discarded => Ok(RentalFeeAnswer::Discarded),
            RentalFeeAnswerDto::ToReview => Ok(RentalFeeAnswer::ToReview),
        }
    }
}
