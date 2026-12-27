use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::DealName;
use crate::application::usecases::commission::CommissionDetails;
use crate::application::usecases::commission::confirm::{ConfirmCommissionRequest, Installments};
use crate::application::usecases::commission::list::{
    CommissionView, ListCommissionsRequest, ListCommissionsResponse,
};
use crate::application::usecases::commission::partner::PartnerStep;
use crate::enterprise::entities::{InstallmentPart, PartnerData, ShareInput, SimilarIncome};
use crate::enterprise::value_objects::Amount;
use crate::infra::http::dto::{
    CommissionIssueDto, CommissionStatusDto, EntryStatusDto, business_date,
};
use crate::infra::http::entry_dto::EntryReferenceDto;

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum CommissionViewDto {
    ToReview,
    Issues,
    Confirmed,
    Closed,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListCommissionsQuery {
    #[param(inline)]
    view: CommissionViewDto,
    page: Option<u32>,
    per_page: Option<u32>,
}

impl ListCommissionsQuery {
    pub fn request(self) -> Result<ListCommissionsRequest, UseCaseError> {
        Ok(ListCommissionsRequest {
            view: match self.view {
                CommissionViewDto::ToReview => CommissionView::ToReview,
                CommissionViewDto::Issues => CommissionView::Issues,
                CommissionViewDto::Confirmed => CommissionView::Confirmed,
                CommissionViewDto::Closed => CommissionView::Closed,
            },
            page: PageRequest::new(self.page, self.per_page)?,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "property_title is null when the deal has none or could not be read, and buyer_name also when this person has no access to customers"
)]
struct CommissionDealDto {
    id: Uuid,
    property_title: Option<String>,
    buyer_name: Option<String>,
    /// False when this person has no access to customers or does not see the deal, when it was removed or left with its broker, and when it could not be read.
    can_open: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The entries of the commission as they are now, in cents. The cancelled and the removed ones are not counted"
)]
struct CommissionEntriesDto {
    settled_count: u32,
    pending_count: u32,
    received: i64,
    pending: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The other broker of the sale and their share, in cents, which is one expense of the book of the commission. own is amount less share. percentage is null when the share was typed as an amount. status is the one of the expense: pending (still to be passed on, planned for date), settled (passed on on date) or cancelled (the deal was reopened)"
)]
struct CommissionPartnerDto {
    name: String,
    creci: String,
    creci_state: String,
    #[schema(example = "40.0000")]
    percentage: Option<String>,
    share: i64,
    own: i64,
    status: EntryStatusDto,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    category: Uuid,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Amounts in cents. fee is the one of the deal and never changes; amount is the one confirmed. status: to_review, discarded, confirmed, issue (the deal was reopened and nothing was changed, because of issue_reason), resolved (an issue already handled) or reopened (closed by the reopening, and its entries, if any, cancelled). issue_reason: received (some of it was already received), passed_on (nothing was received, but the share of the partner was already passed on) or transfer (nothing was received, but an entry is linked to a transfer). version goes back in every change of the partner. reviewed_on is the day it was confirmed or discarded"
)]
struct CommissionDto {
    id: Uuid,
    version: i32,
    status: CommissionStatusDto,
    issue_reason: Option<CommissionIssueDto>,
    deal: CommissionDealDto,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    closed_on: Date,
    sale_value: i64,
    fee: i64,
    #[schema(example = "2.6000")]
    fee_percentage: String,
    book: Option<EntryReferenceDto>,
    amount: Option<i64>,
    entries: CommissionEntriesDto,
    partner: Option<CommissionPartnerDto>,
    has_other_issue: bool,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    reviewed_on: Option<Date>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    reopened_on: Option<Date>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    resolved_on: Option<Date>,
}

impl From<CommissionDetails> for CommissionDto {
    fn from(details: CommissionDetails) -> Self {
        let record = details.commission.record();
        let day = |instant: Option<OffsetDateTime>| instant.map(clock::business_date);
        let (property_title, buyer_name, can_open) = match details.deal {
            Some(DealName {
                property_title,
                buyer_name,
                can_open,
                ..
            }) => (property_title, buyer_name, can_open),
            None => (None, None, false),
        };
        let amounts = record.partner.as_ref().zip(record.amount);
        let partner = amounts.zip(details.share.as_ref());
        let partner = partner.map(|((partner, amount), entry)| CommissionPartnerDto {
            name: partner.name.clone(),
            creci: partner.creci.clone(),
            creci_state: partner.creci_state.clone(),
            percentage: partner.percentage.map(|percentage| percentage.to_string()),
            share: partner.share.cents(),
            own: amount.cents() - partner.share.cents(),
            status: entry.data().status.into(),
            date: entry.data().date,
            category: entry.data().category_id,
        });
        Self {
            id: record.id,
            version: record.version,
            status: record.status.into(),
            issue_reason: record.issue.map(Into::into),
            deal: CommissionDealDto {
                id: record.deal.deal_id,
                property_title,
                buyer_name,
                can_open,
            },
            closed_on: record.deal.closed_on,
            sale_value: record.deal.sale_value,
            fee: record.deal.fee,
            fee_percentage: record.deal.fee_percentage.to_string(),
            book: details.book.map(|book| EntryReferenceDto {
                id: book.id(),
                name: book.name().into(),
            }),
            amount: record.amount.map(Amount::cents),
            entries: CommissionEntriesDto {
                settled_count: details.totals.settled_count,
                pending_count: details.totals.pending_count,
                received: details.totals.received,
                pending: details.totals.pending,
            },
            partner,
            has_other_issue: details.has_other_issue,
            reviewed_on: day(record.reviewed_at),
            reopened_on: day(record.reopened_at),
            resolved_on: day(record.resolved_at),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CommissionResponse {
    data: CommissionDto,
}

impl From<CommissionDetails> for CommissionResponse {
    fn from(details: CommissionDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct CommissionCountsDto {
    to_review: u64,
    issues: u64,
}

#[derive(Serialize, ToSchema)]
pub struct CommissionListResponse {
    data: Vec<CommissionDto>,
    meta: PageMeta,
    counts: CommissionCountsDto,
}

impl From<ListCommissionsResponse> for CommissionListResponse {
    fn from(response: ListCommissionsResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
            counts: CommissionCountsDto {
                to_review: response.to_review,
                issues: response.issues,
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
struct CommissionPartBody {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Send date and installments to split amount equally, one month apart, or parts with each date and amount when the person edited them, never both. accepts_difference is true only after the person agreed that the parts do not add up to amount"
)]
pub struct ConfirmCommissionBody {
    book: Uuid,
    category: Uuid,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    #[serde(default, with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    date: Option<Date>,
    #[schema(minimum = 1, maximum = 120)]
    installments: Option<u16>,
    #[schema(max_items = 120)]
    parts: Option<Vec<CommissionPartBody>>,
    #[serde(default)]
    accepts_difference: bool,
    /// After the answer 409 with the code `similar_income`, the id that came in it, when the person said that it is other money. If another one is the nearest by then, the answer is 409 again.
    similar_income_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The partner is always a broker, with the number and the state of the CRECI. Send percentage, of the amount confirmed, or amount, in cents, never both. date is the day it is planned to be passed on. version is the one of the commission the person was looking at"
)]
pub struct SaveCommissionPartnerBody {
    pub version: i32,
    #[schema(max_length = 120)]
    name: String,
    #[schema(max_length = 20)]
    creci: String,
    #[schema(example = "GO")]
    creci_state: String,
    #[schema(example = "33.3333")]
    percentage: Option<String>,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: Option<i64>,
    category: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
}

impl SaveCommissionPartnerBody {
    pub fn step(self) -> Result<PartnerStep, UseCaseError> {
        let share = match (self.percentage, self.amount) {
            (Some(percentage), None) => ShareInput::Percentage(percentage),
            (None, Some(amount)) => ShareInput::Amount(amount),
            _ => {
                return Err(UseCaseError::validation(
                    "amount",
                    "Informe a porcentagem ou o valor, um dos dois.",
                ));
            }
        };
        Ok(PartnerStep::Save {
            partner: PartnerData {
                name: self.name,
                creci: self.creci,
                creci_state: self.creci_state,
                share,
            },
            category_id: self.category,
            date: self.date,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct SettleCommissionPartnerBody {
    pub version: i32,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    /// The account of the book the money left, if the person chose one.
    account: Option<Uuid>,
}

impl SettleCommissionPartnerBody {
    pub fn step(self) -> PartnerStep {
        PartnerStep::PassOn {
            date: self.date,
            account_id: self.account,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SimilarIncomeDto {
    id: Uuid,
    /// Always the chosen one in a commission. The entry of a fee may be in another one that this person opens.
    book_id: Uuid,
    amount: i64,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    description: String,
    /// settled: the money came in on date. pending: it did not come in yet, and date is only the planned day. Never cancelled.
    status: EntryStatusDto,
    /// How many there are, with this one, the nearest to an installment.
    count: usize,
}

#[derive(Serialize, ToSchema)]
struct ConfirmCommissionErrorDetail {
    #[schema(example = "similar_income")]
    code: &'static str,
    message: &'static str,
    field: Option<String>,
    #[schema(required = false)]
    similar_income: SimilarIncomeDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "similar_income comes only with the code similar_income; every other 409 has the usual shape"
)]
pub struct ConfirmCommissionErrorBody {
    error: ConfirmCommissionErrorDetail,
}

impl From<SimilarIncome> for ConfirmCommissionErrorBody {
    fn from(similar: SimilarIncome) -> Self {
        Self::asking(
            similar,
            "Já existe uma receita deste valor no livro. \
             Confira se é o dinheiro desta comissão antes de confirmar.",
        )
    }
}

impl ConfirmCommissionErrorBody {
    pub fn asking(similar: SimilarIncome, message: &'static str) -> Self {
        Self {
            error: ConfirmCommissionErrorDetail {
                code: "similar_income",
                message,
                field: None,
                similar_income: SimilarIncomeDto {
                    id: similar.id,
                    book_id: similar.book_id,
                    amount: similar.amount.cents(),
                    date: similar.date,
                    description: similar.description,
                    status: similar.status.into(),
                    count: similar.count,
                },
            },
        }
    }
}

impl ConfirmCommissionBody {
    pub fn request(
        self,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ConfirmCommissionRequest, UseCaseError> {
        let needed = |field: &str| UseCaseError::validation(field, "Preencha este campo.");
        let installments = match (self.parts, self.date, self.installments) {
            (Some(parts), None, None) => Installments::Edited(
                parts
                    .into_iter()
                    .enumerate()
                    .map(|(index, part)| {
                        Ok(InstallmentPart {
                            date: part.date,
                            amount: Amount::new(&format!("parts[{index}].amount"), part.amount)?,
                        })
                    })
                    .collect::<Result<_, UseCaseError>>()?,
            ),
            (Some(_), _, _) => {
                return Err(UseCaseError::validation(
                    "parts",
                    "Envie as parcelas ou a divisão em partes iguais, não as duas.",
                ));
            }
            (None, first_date, count) => Installments::Equal {
                first_date: first_date.ok_or_else(|| needed("date"))?,
                count: count.ok_or_else(|| needed("installments"))?,
            },
        };
        Ok(ConfirmCommissionRequest {
            id,
            book_id: self.book,
            category_id: self.category,
            amount: Amount::new("amount", self.amount)?,
            installments,
            accepts_difference: self.accepts_difference,
            similar_income_id: self.similar_income_id,
            now,
        })
    }
}
