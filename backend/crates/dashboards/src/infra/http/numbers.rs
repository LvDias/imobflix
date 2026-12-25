use std::sync::Arc;
use std::time::Duration;

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use time::Date;
use utoipa::ToSchema;

use super::{MAX_BODY_BYTES, cards_of};
use crate::application::numbers::{
    Counted, CreditCard, Invoice, InvoiceStatus, NumberReader, ReadingLimit,
};
use crate::application::usecases::numbers::read::{
    CardNumbers, CardState, NamedRow, ReadNumbersUseCase, ReadyNumbers,
};
use crate::enterprise::value_objects::{Grouping, Measure};
use crate::infra::card::DashboardAskDto;

/// The reading never takes longer, and the page shows what arrived. The session and the limit of readings are
/// checked before it, outside this time.
const READING_TIME: Duration = Duration::from_secs(8);

time::serde::format_description!(business_date, Date, "[year]-[month]-[day]");

pub fn numbers_router(reader: Arc<dyn NumberReader>, limit: Arc<dyn ReadingLimit>) -> Router {
    let use_case = ReadNumbersUseCase::new(reader, limit, READING_TIME);
    Router::new()
        .route("/dashboard-numbers", post(read_dashboard_numbers))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(Arc::new(use_case))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadDashboardNumbersBody {
    /// Of a stored dashboard, of the ready-made one or of one being arranged. Up to 24.
    #[schema(max_items = 24)]
    cards: Vec<DashboardAskDto>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DashboardNumbersStateDto {
    Ok,
    NoAccess,
    Failed,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DashboardUnitDto {
    Cents,
    Count,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DashboardCountedDto {
    /// All of an individual account.
    Account,
    /// All of the agency.
    Agency,
    /// Only the ones that the person captures.
    Captured,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DashboardInvoiceStatusDto {
    Open,
    Closed,
    Late,
    Paid,
}

/// In cents, as `InvoiceSummaryDto`: total = pending + settled.
#[derive(Serialize, ToSchema)]
struct DashboardInvoiceDto {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    closing_on: Date,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    due_on: Date,
    /// Null when the invoice closed with nothing in it.
    #[schema(required = true)]
    status: Option<DashboardInvoiceStatusDto>,
    total: i64,
    pending: i64,
    pending_count: i64,
    settled: i64,
}

/// The credit card as its screen shows it, in cents. `available` is negative when the limit is exceeded. `invoice` is
/// the oldest one with something pending or, with nothing pending, the open one.
#[derive(Serialize, ToSchema)]
struct DashboardCreditCardDto {
    name: String,
    limit: i64,
    available: i64,
    invoice: DashboardInvoiceDto,
}

#[derive(Serialize, ToSchema)]
struct DashboardColumnDto {
    /// One word, which a formula writes as `[Título].Receitas`.
    #[schema(example = "Receitas")]
    label: &'static str,
    /// Of everything, also of what does not fit in `rows`. Null: there is no value yet, which is not zero.
    #[schema(required = true)]
    total: Option<i64>,
    /// Of the month before. Null when the period is not one month.
    #[schema(required = true)]
    previous_total: Option<i64>,
}

#[derive(Serialize, ToSchema)]
struct DashboardRowDto {
    /// A month as 2026-12, an id or a code.
    key: String,
    /// The month comes whole, as "Dezembro de 2026".
    label: String,
    /// In the order of `columns`. Null: there are deals and none has a value yet, which is not zero.
    values: Vec<Option<i64>>,
}

#[derive(Serialize, ToSchema)]
struct DashboardNumbersDto {
    id: String,
    /// `no_access` never says why. `failed`: ask again. In both, nothing else comes.
    state: DashboardNumbersStateDto,
    #[schema(required = true)]
    unit: Option<DashboardUnitDto>,
    /// The days that the period meant now, both included. Null without a period, and in the sums of the rentals that are of every month: only what is to be received is of one month.
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date, required = true)]
    from: Option<Date>,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date, required = true)]
    to: Option<Date>,
    /// One word. Null without `group_by`.
    #[schema(required = true, example = "Categoria")]
    group_label: Option<&'static str>,
    /// One for each measure, in order. The first is the number of the card.
    columns: Vec<DashboardColumnDto>,
    /// Null without `group_by`. By month, every month of the period comes, with zero where there was nothing.
    #[schema(required = true)]
    rows: Option<Vec<DashboardRowDto>>,
    /// False: there were more than 1,000 rows, and only the first came.
    is_whole: bool,
    /// False: a part of what the card sums was not reached.
    covers_everything: bool,
    /// Lost deals without the day of the loss, which the period leaves out. Null in every other card.
    #[schema(required = true)]
    undated: Option<u64>,
    /// Which properties are in the numbers, for the card to say it. Null in every other card.
    #[schema(required = true)]
    counted: Option<DashboardCountedDto>,
    /// With both measures of `credit_card`. Null in every other card.
    #[schema(required = true)]
    credit_card: Option<DashboardCreditCardDto>,
}

#[derive(Serialize, ToSchema)]
pub struct DashboardNumbersResponse {
    /// One for each card, in the order of the request.
    data: Vec<DashboardNumbersDto>,
}

impl From<CardNumbers> for DashboardNumbersDto {
    fn from(card: CardNumbers) -> Self {
        let without = |id, state| Self {
            id,
            state,
            unit: None,
            from: None,
            to: None,
            group_label: None,
            columns: Vec::new(),
            rows: None,
            is_whole: true,
            covers_everything: true,
            undated: None,
            counted: None,
            credit_card: None,
        };
        let ready = match card.state {
            CardState::Ready(ready) => ready,
            CardState::NoAccess => return without(card.id, DashboardNumbersStateDto::NoAccess),
            CardState::Failed => return without(card.id, DashboardNumbersStateDto::Failed),
        };
        let ReadyNumbers {
            measures,
            group_by,
            span,
            columns,
            rows,
            is_whole,
            undated,
            counted,
            credit_card,
        } = ready;
        Self {
            id: card.id,
            state: DashboardNumbersStateDto::Ok,
            unit: Some(match measures.contains(&Measure::Count) {
                true => DashboardUnitDto::Count,
                false => DashboardUnitDto::Cents,
            }),
            from: span.map(|span| span.from),
            to: span.map(|span| span.to),
            group_label: group_by.map(group_label),
            columns: measures
                .into_iter()
                .zip(columns)
                .map(|(measure, column)| DashboardColumnDto {
                    label: measure_label(measure),
                    total: column.total,
                    previous_total: column.previous,
                })
                .collect(),
            rows: rows.map(|rows| rows.into_iter().map(Into::into).collect()),
            is_whole,
            // shortcut: a card reads one book, which opens whole or not at all, until a card reads several.
            covers_everything: true,
            undated,
            counted: counted.map(|counted| match counted {
                Counted::Account => DashboardCountedDto::Account,
                Counted::Agency => DashboardCountedDto::Agency,
                Counted::Captured => DashboardCountedDto::Captured,
            }),
            credit_card: credit_card.map(Into::into),
        }
    }
}

impl From<CreditCard> for DashboardCreditCardDto {
    fn from(card: CreditCard) -> Self {
        Self {
            name: card.name,
            limit: card.limit,
            available: card.available,
            invoice: card.invoice.into(),
        }
    }
}

impl From<Invoice> for DashboardInvoiceDto {
    fn from(invoice: Invoice) -> Self {
        Self {
            closing_on: invoice.closing_on,
            due_on: invoice.due_on,
            status: invoice.status.map(|status| match status {
                InvoiceStatus::Open => DashboardInvoiceStatusDto::Open,
                InvoiceStatus::Closed => DashboardInvoiceStatusDto::Closed,
                InvoiceStatus::Late => DashboardInvoiceStatusDto::Late,
                InvoiceStatus::Paid => DashboardInvoiceStatusDto::Paid,
            }),
            total: invoice.pending + invoice.settled,
            pending: invoice.pending,
            pending_count: invoice.pending_count,
            settled: invoice.settled,
        }
    }
}

impl From<NamedRow> for DashboardRowDto {
    fn from(row: NamedRow) -> Self {
        Self {
            key: row.key,
            label: row.name,
            values: row.values,
        }
    }
}

fn measure_label(measure: Measure) -> &'static str {
    match measure {
        Measure::Income => "Receitas",
        Measure::Expense => "Gastos",
        Measure::Result => "Resultado",
        Measure::Balance => "Saldo",
        Measure::Count => "Quantidade",
        Measure::Value => "Valor",
        Measure::ToReceive => "Receber",
        Measure::Late => "Atraso",
        Measure::ToTransfer => "Repassar",
        Measure::Fee => "Taxa",
        Measure::ToPay => "Fatura",
        Measure::Available => "Disponível",
    }
}

fn group_label(group: Grouping) -> &'static str {
    match group {
        Grouping::Month => "Mês",
        Grouping::Category => "Categoria",
        Grouping::Stage => "Etapa",
        Grouping::Reason => "Motivo",
        Grouping::Origin => "Origem",
        Grouping::Status => "Situação",
        Grouping::Purpose => "Finalidade",
        Grouping::PropertyCategory => "Tipo",
    }
}

#[utoipa::path(
    post,
    path = "/dashboard-numbers",
    tag = "dashboards",
    operation_id = "readDashboardNumbers",
    request_body = ReadDashboardNumbersBody,
    responses(
        (status = 200, description = "Nothing is stored. Each card is answered by itself, with the calculation and the access of the screen that its numbers come from, checked now. A book, category or credit card of another account, an invented or a removed one, a role that does not open it and a part that is off are all `no_access`. What does not arrive in 8 seconds is `failed`", body = DashboardNumbersResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid field, as `cards[2].period`: nothing is read. Up to 24 cards and 5 books", body = ErrorBody),
        (status = 429, description = "More than 60 readings in one minute", body = ErrorBody),
    )
)]
pub async fn read_dashboard_numbers(
    State(use_case): State<Arc<ReadNumbersUseCase>>,
    actor: Actor,
    body: Result<Json<ReadDashboardNumbersBody>, JsonRejection>,
) -> Result<Json<DashboardNumbersResponse>, UseCaseError> {
    let Json(body) = body?;
    let cards = cards_of(body.cards.into_iter().map(Into::into).collect())?;
    let numbers = use_case.handle(&actor, cards).await?;
    Ok(Json(DashboardNumbersResponse {
        data: numbers.into_iter().map(Into::into).collect(),
    }))
}
