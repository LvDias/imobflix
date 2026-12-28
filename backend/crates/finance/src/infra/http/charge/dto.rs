use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::FinanceMember;
use crate::application::usecases::charge::get::GetChargeResponse;
use crate::application::usecases::charge::list::{LateTotal, ListChargesResponse};
use crate::application::usecases::charge::list_notices::ListChargeNoticesResponse;
use crate::application::usecases::charge::pay::PayChargeRequest;
use crate::application::usecases::charge::register::RegisterChargeRequest;
use crate::application::usecases::charge::update::UpdateChargeRequest;
use crate::application::usecases::charge::{ChargeDetails, ChargeFields};
use crate::enterprise::entities::{Book, ChargePayment, ChargeStatus, Entry};
use crate::enterprise::value_objects::{Amount, BillingDay, ChargeSchedule, Frequency};
use crate::infra::http::dto::{EntryStatusDto, PaymentMethodDto, business_date};

#[derive(Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChargeFrequencyDto {
    Monthly,
    Yearly,
}

impl From<ChargeFrequencyDto> for Frequency {
    fn from(frequency: ChargeFrequencyDto) -> Self {
        match frequency {
            ChargeFrequencyDto::Monthly => Self::Monthly,
            ChargeFrequencyDto::Yearly => Self::Yearly,
        }
    }
}

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChargeStatusDto {
    UpToDate,
    Due,
    Late,
    Ended,
}

impl From<ChargeStatus> for ChargeStatusDto {
    fn from(status: ChargeStatus) -> Self {
        match status {
            ChargeStatus::UpToDate => Self::UpToDate,
            ChargeStatus::Due => Self::Due,
            ChargeStatus::Late => Self::Late,
            ChargeStatus::Ended => Self::Ended,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ChargeReferenceDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Amounts in cents. status is about the dates: a deactivated charge (is_active false) keeps its own, and is shown apart. next_due_date is the cycle a payment names; it and next_notice_date are null once ended. late_total is late_count times amount, and stops on ended_on. responsible is null when that person no longer opens the book: the notices go to the owner. enters_on_due: on the due day its expense enters the book by itself, pending. waiting has the dates of the ones that entered and nobody paid: paying that due date settles the same expense"
)]
pub struct ChargeDto {
    id: Uuid,
    book_id: Uuid,
    version: i32,
    name: String,
    payment_method: PaymentMethodDto,
    card: Option<ChargeReferenceDto>,
    amount: i64,
    frequency: ChargeFrequencyDto,
    month: Option<u8>,
    due_day: u8,
    notice_day: u8,
    category: ChargeReferenceDto,
    subcategory: Option<ChargeReferenceDto>,
    responsible: Option<ChargeReferenceDto>,
    is_active: bool,
    notify: bool,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    paid_until: Option<Date>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    ended_on: Option<Date>,
    external_reference: Option<String>,
    status: ChargeStatusDto,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    next_due_date: Option<Date>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    next_notice_date: Option<Date>,
    late_count: u32,
    late_total: i64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    enters_on_due: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    waiting: Vec<String>,
}

impl From<ChargeDetails> for ChargeDto {
    fn from(details: ChargeDetails) -> Self {
        let data = details.charge.data().clone();
        let reference = |id: Option<Uuid>, name: Option<String>| {
            id.zip(name)
                .map(|(id, name)| ChargeReferenceDto { id, name })
        };
        Self {
            id: details.charge.id(),
            book_id: details.charge.book_id(),
            version: details.charge.version(),
            name: data.name,
            payment_method: data.payment_method.into(),
            card: reference(data.card_id, details.card),
            amount: data.amount.cents(),
            frequency: match data.schedule.due_month() {
                None => ChargeFrequencyDto::Monthly,
                Some(_) => ChargeFrequencyDto::Yearly,
            },
            month: data.schedule.due_month(),
            due_day: data.schedule.due_day().get(),
            notice_day: data.schedule.notice_day().get(),
            category: ChargeReferenceDto {
                id: data.category_id,
                name: details.category,
            },
            subcategory: reference(data.subcategory_id, details.subcategory),
            responsible: details.responsible.map(|member| ChargeReferenceDto {
                id: member.id,
                name: member.name,
            }),
            is_active: data.is_active,
            notify: data.notify,
            paid_until: data.paid_until,
            ended_on: data.ended_on,
            external_reference: data.external_reference,
            status: details.status.into(),
            next_due_date: details.next_due_date,
            next_notice_date: details.next_notice_date,
            late_count: details.late_count,
            late_total: details.late_total,
            enters_on_due: data.enters_on_due,
            waiting: details.waiting.iter().map(Date::to_string).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ChargeResponse {
    data: ChargeDto,
}

impl From<ChargeDetails> for ChargeResponse {
    fn from(details: ChargeDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ChargePaymentDto {
    id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    due_date: Date,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    amount: i64,
    entry_id: Uuid,
    entry_status: EntryStatusDto,
}

impl From<(ChargePayment, Entry)> for ChargePaymentDto {
    fn from((payment, entry): (ChargePayment, Entry)) -> Self {
        Self {
            id: payment.id,
            due_date: payment.due_date,
            date: entry.data().date,
            amount: entry.data().amount.cents(),
            entry_id: entry.id(),
            entry_status: entry.data().status.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ChargeWithPaymentsResponse {
    data: ChargeDto,
    payments: Vec<ChargePaymentDto>,
}

impl From<GetChargeResponse> for ChargeWithPaymentsResponse {
    fn from(response: GetChargeResponse) -> Self {
        Self {
            data: response.data.into(),
            payments: response.payments.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ChargeLateTotalDto {
    amount: i64,
    charges: u32,
}

impl From<LateTotal> for ChargeLateTotalDto {
    fn from(total: LateTotal) -> Self {
        Self {
            amount: total.amount,
            charges: total.charges,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ChargeTotalsDto {
    late: ChargeLateTotalDto,
    late_deactivated: ChargeLateTotalDto,
}

#[derive(Serialize, ToSchema)]
pub struct ChargeResponsibleDto {
    id: Uuid,
    name: String,
    is_current_user: bool,
}

#[derive(Serialize, ToSchema)]
pub struct ChargeListResponse {
    data: Vec<ChargeDto>,
    totals: ChargeTotalsDto,
    responsibles: Vec<ChargeResponsibleDto>,
}

impl ChargeListResponse {
    pub fn new(response: ListChargesResponse, user_id: Uuid) -> Self {
        let responsible = |member: FinanceMember| ChargeResponsibleDto {
            id: member.id,
            is_current_user: member.user_id == user_id,
            name: member.name,
        };
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            totals: ChargeTotalsDto {
                late: response.late.into(),
                late_deactivated: response.late_deactivated.into(),
            },
            responsibles: response.responsibles.into_iter().map(responsible).collect(),
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListChargeNoticesQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
pub struct ChargeNoticeDto {
    book: ChargeReferenceDto,
    charge: ChargeDto,
}

#[derive(Serialize, ToSchema)]
pub struct ChargeNoticeCountDto {
    book: ChargeReferenceDto,
    count: usize,
}

#[derive(Serialize, ToSchema)]
pub struct ChargeNoticeListResponse {
    data: Vec<ChargeNoticeDto>,
    meta: PageMeta,
    books: Vec<ChargeNoticeCountDto>,
}

impl From<ListChargeNoticesResponse> for ChargeNoticeListResponse {
    fn from(response: ListChargeNoticesResponse) -> Self {
        let reference = |book: &Book| ChargeReferenceDto {
            id: book.id(),
            name: book.name().into(),
        };
        Self {
            data: response
                .data
                .into_iter()
                .map(|(book, details)| ChargeNoticeDto {
                    book: reference(&book),
                    charge: details.into(),
                })
                .collect(),
            meta: response.meta,
            books: response
                .books
                .iter()
                .map(|(book, count)| ChargeNoticeCountDto {
                    book: reference(book),
                    count: *count,
                })
                .collect(),
        }
    }
}

struct Fields {
    name: String,
    payment_method: PaymentMethodDto,
    card: Option<Uuid>,
    amount: i64,
    frequency: ChargeFrequencyDto,
    month: Option<u8>,
    due_day: i64,
    notice_day: i64,
    category: Uuid,
    subcategory: Option<Uuid>,
    responsible: Uuid,
    notify: bool,
    paid_until: Option<Date>,
    enters_on_due: Option<bool>,
}

impl TryFrom<Fields> for ChargeFields {
    type Error = UseCaseError;

    fn try_from(fields: Fields) -> Result<Self, Self::Error> {
        Ok(Self {
            name: fields.name,
            payment_method: fields.payment_method.into(),
            card_id: fields.card,
            amount: Amount::new("amount", fields.amount)?,
            schedule: ChargeSchedule::new(
                fields.frequency.into(),
                fields.month,
                BillingDay::new("due_day", fields.due_day)?,
                BillingDay::new("notice_day", fields.notice_day)?,
            )?,
            category_id: fields.category,
            subcategory_id: fields.subcategory,
            responsible_id: fields.responsible,
            notify: fields.notify,
            paid_until: fields.paid_until,
            enters_on_due: fields.enters_on_due,
        })
    }
}

macro_rules! fields {
    ($body:ident) => {
        Fields {
            name: $body.name,
            payment_method: $body.payment_method,
            card: $body.card,
            amount: $body.amount,
            frequency: $body.frequency,
            month: $body.month,
            due_day: $body.due_day,
            notice_day: $body.notice_day,
            category: $body.category,
            subcategory: $body.subcategory,
            responsible: $body.responsible,
            notify: $body.notify,
            paid_until: $body.paid_until,
            enters_on_due: $body.enters_on_due,
        }
    };
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "amount is in cents. month only for a yearly charge. Without paid_until the first cycle is the next due date from today on. enters_on_due only with auto_charges_enabled: true is 422 without it"
)]
pub struct RegisterChargeBody {
    action_id: Uuid,
    #[schema(max_length = 60)]
    name: String,
    payment_method: PaymentMethodDto,
    card: Option<Uuid>,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    frequency: ChargeFrequencyDto,
    #[schema(minimum = 1, maximum = 12)]
    month: Option<u8>,
    #[schema(minimum = 1, maximum = 31)]
    due_day: i64,
    #[schema(minimum = 1, maximum = 31)]
    notice_day: i64,
    category: Uuid,
    subcategory: Option<Uuid>,
    responsible: Uuid,
    notify: bool,
    #[serde(default, with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    paid_until: Option<Date>,
    #[schema(max_length = 100)]
    external_reference: Option<String>,
    pub enters_on_due: Option<bool>,
}

impl RegisterChargeBody {
    pub fn request(
        self,
        book_id: Uuid,
        today: Date,
    ) -> Result<RegisterChargeRequest, UseCaseError> {
        Ok(RegisterChargeRequest {
            book_id,
            action_id: self.action_id,
            today,
            external_reference: self.external_reference,
            fields: fields!(self).try_into()?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole form: a field that is empty goes as null, and leaving it out is refused. version is the one the person was looking at. enters_on_due left out keeps what is saved, and true is 422 without auto_charges_enabled"
)]
pub struct UpdateChargeBody {
    version: i32,
    #[schema(max_length = 60)]
    name: String,
    payment_method: PaymentMethodDto,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    card: Option<Uuid>,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    frequency: ChargeFrequencyDto,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true, minimum = 1, maximum = 12)]
    month: Option<u8>,
    #[schema(minimum = 1, maximum = 31)]
    due_day: i64,
    #[schema(minimum = 1, maximum = 31)]
    notice_day: i64,
    category: Uuid,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    subcategory: Option<Uuid>,
    responsible: Uuid,
    notify: bool,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date, required = true)]
    paid_until: Option<Date>,
    pub enters_on_due: Option<bool>,
}

impl UpdateChargeBody {
    pub fn request(
        self,
        book_id: Uuid,
        id: Uuid,
        today: Date,
    ) -> Result<UpdateChargeRequest, UseCaseError> {
        Ok(UpdateChargeRequest {
            book_id,
            id,
            version: self.version,
            today,
            fields: fields!(self).try_into()?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct SetChargeActiveBody {
    pub version: i32,
    pub is_active: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct EndChargeBody {
    pub version: i32,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "due_date is the cycle being paid, the next_due_date on the screen. date and amount are those of the expense. version is the one the person was looking at: another one is 409 conflict. action_id is the same while the same payment is sent again, and the first answer counts: a new one for another date or amount. Without them only due_date is compared"
)]
pub struct PayChargeBody {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    due_date: Date,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    version: Option<i32>,
    action_id: Option<Uuid>,
}

impl PayChargeBody {
    pub fn request(
        self,
        book_id: Uuid,
        id: Uuid,
        today: Date,
    ) -> Result<PayChargeRequest, UseCaseError> {
        Ok(PayChargeRequest {
            book_id,
            id,
            due_date: self.due_date,
            date: self.date,
            amount: Amount::new("amount", self.amount)?,
            version: self.version,
            action_id: self.action_id,
            today,
        })
    }
}
