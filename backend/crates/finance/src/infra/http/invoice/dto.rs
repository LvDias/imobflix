use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::invoice::get::InvoiceDetails;
use crate::application::usecases::invoice::list_cards::CardUsage;
use crate::application::usecases::invoice::pay::PayInvoiceRequest;
use crate::application::usecases::invoice::{EntryInvoice, InvoiceSummary, PaymentDetails};
use crate::enterprise::entities::{Card, InvoicePeriod, InvoiceStatus};
use crate::infra::http::dto::business_date;
use crate::infra::http::entry_dto::{EntryDto, EntryReferenceDto};

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceStatusDto {
    Open,
    Closed,
    Late,
    Paid,
}

impl From<InvoiceStatus> for InvoiceStatusDto {
    fn from(status: InvoiceStatus) -> Self {
        match status {
            InvoiceStatus::Open => Self::Open,
            InvoiceStatus::Closed => Self::Closed,
            InvoiceStatus::Late => Self::Late,
            InvoiceStatus::Paid => Self::Paid,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "closing_on identifies an invoice of a card in the addresses. The name of the invoice is the month of due_on"
)]
struct InvoicePeriodDto {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    closing_on: Date,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    due_on: Date,
}

impl From<InvoicePeriod> for InvoicePeriodDto {
    fn from(period: InvoicePeriod) -> Self {
        Self {
            closing_on: period.closing_on,
            due_on: period.due_on,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "In cents, without what is cancelled. total = pending + settled. Only closed and late can be paid, and what is paid is pending. status is null when the invoice closed with nothing in it"
)]
struct InvoiceSummaryDto {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    closing_on: Date,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    due_on: Date,
    status: Option<InvoiceStatusDto>,
    total: i64,
    pending: i64,
    pending_count: i64,
    settled: i64,
}

impl From<InvoiceSummary> for InvoiceSummaryDto {
    fn from(summary: InvoiceSummary) -> Self {
        let totals = summary.totals;
        Self {
            closing_on: summary.period.closing_on,
            due_on: summary.period.due_on,
            status: summary.status.map(Into::into),
            total: totals.pending + totals.settled,
            pending: totals.pending,
            pending_count: totals.pending_count,
            settled: totals.settled,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "In cents. used is everything pending on the card, future installments included; available is negative when the limit is exceeded. invoice is the oldest one with something pending or, with nothing pending, the open one"
)]
struct CardUsageDto {
    id: Uuid,
    name: String,
    limit: i64,
    closing_day: u8,
    due_day: u8,
    used: i64,
    available: i64,
    invoice: InvoiceSummaryDto,
}

#[derive(Serialize, ToSchema)]
pub struct CardUsageListResponse {
    data: Vec<CardUsageDto>,
}

impl From<Vec<CardUsage>> for CardUsageListResponse {
    fn from(cards: Vec<CardUsage>) -> Self {
        let data = cards
            .into_iter()
            .map(|usage| {
                let card = usage.card.data();
                CardUsageDto {
                    id: usage.card.id(),
                    name: card.name.clone(),
                    limit: card.limit.cents(),
                    closing_day: card.closing_day.get(),
                    due_day: card.due_day.get(),
                    used: usage.used,
                    available: usage.available,
                    invoice: usage.invoice.into(),
                }
            })
            .collect();
        Self { data }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "total is in cents and entry_count says how many entries it settled")]
struct InvoicePaymentDto {
    id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    closing_on: Date,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    account: EntryReferenceDto,
    total: i64,
    entry_count: i64,
}

impl From<PaymentDetails> for InvoicePaymentDto {
    fn from(details: PaymentDetails) -> Self {
        let payment = details.payment;
        Self {
            id: payment.id,
            closing_on: payment.closing_on,
            date: payment.paid_on,
            account: EntryReferenceDto {
                id: payment.account_id,
                name: details.account,
            },
            total: payment.total,
            entry_count: payment.entry_count,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct InvoicePaymentResponse {
    data: InvoicePaymentDto,
}

impl From<PaymentDetails> for InvoicePaymentResponse {
    fn from(details: PaymentDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "entries has every purchase, newest first and cancelled ones included; never paginated. payments has more than one when something entered after the first"
)]
struct InvoiceDto {
    card: EntryReferenceDto,
    summary: InvoiceSummaryDto,
    previous: InvoicePeriodDto,
    next: InvoicePeriodDto,
    entries: Vec<EntryDto>,
    payments: Vec<InvoicePaymentDto>,
}

#[derive(Serialize, ToSchema)]
pub struct InvoiceResponse {
    data: InvoiceDto,
}

fn reference(card: &Card) -> EntryReferenceDto {
    EntryReferenceDto {
        id: card.id(),
        name: card.data().name.clone(),
    }
}

impl From<InvoiceDetails> for InvoiceResponse {
    fn from(details: InvoiceDetails) -> Self {
        Self {
            data: InvoiceDto {
                card: reference(&details.card),
                summary: details.summary.into(),
                previous: details.previous.into(),
                next: details.next.into(),
                entries: details.entries.into_iter().map(Into::into).collect(),
                payments: details.payments.into_iter().map(Into::into).collect(),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The invoice of a card entry. previous and next are the ones it can be moved to, null when it cannot"
)]
struct EntryInvoiceDto {
    current: InvoicePeriodDto,
    previous: Option<InvoicePeriodDto>,
    next: Option<InvoicePeriodDto>,
}

#[derive(Serialize, ToSchema)]
pub struct EntryInvoiceResponse {
    data: EntryInvoiceDto,
}

impl From<EntryInvoice> for EntryInvoiceResponse {
    fn from(invoice: EntryInvoice) -> Self {
        Self {
            data: EntryInvoiceDto {
                current: invoice.current.into(),
                previous: invoice.previous.map(Into::into),
                next: invoice.next.map(Into::into),
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "total is the pending amount the person was looking at, in cents: it is never paid in part"
)]
pub struct PayInvoiceBody {
    action_id: Uuid,
    total: i64,
    account: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
}

impl PayInvoiceBody {
    pub fn request(
        self,
        (book_id, card_id): (Uuid, Uuid),
        closing_on: Date,
        today: Date,
    ) -> PayInvoiceRequest {
        PayInvoiceRequest {
            book_id,
            card_id,
            closing_on,
            action_id: self.action_id,
            total: self.total,
            account_id: self.account,
            date: self.date,
            today,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct MoveEntryBody {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    pub closing_on: Date,
}
