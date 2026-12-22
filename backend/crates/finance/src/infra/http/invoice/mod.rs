mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use time::Date;
use time::macros::format_description;
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    CardUsageListResponse, EntryInvoiceResponse, InvoicePaymentResponse, InvoiceResponse,
    MoveEntryBody, PayInvoiceBody,
};
use crate::application::usecases::invoice::InvoiceDesk;
use crate::application::usecases::invoice::get::{GetInvoiceRequest, GetInvoiceUseCase};
use crate::application::usecases::invoice::get_entry_invoice::{
    GetEntryInvoiceRequest, GetEntryInvoiceUseCase,
};
use crate::application::usecases::invoice::list_cards::{
    ListCardUsageRequest, ListCardUsageUseCase,
};
use crate::application::usecases::invoice::move_entry::{MoveEntryRequest, MoveEntryUseCase};
use crate::application::usecases::invoice::pay::PayInvoiceUseCase;
use crate::application::usecases::invoice::undo::{UndoPaymentRequest, UndoPaymentUseCase};
use crate::context::FinanceContext;
use crate::infra::database::{PostgresEntryListRepository, PostgresInvoiceRepository};

#[derive(OpenApi)]
#[openapi(paths(
    list_card_usage,
    get_invoice,
    pay_invoice,
    undo_invoice_payment,
    get_entry_invoice,
    move_entry
))]
pub struct ApiDoc;

#[derive(Clone)]
struct InvoiceState {
    get: Arc<GetInvoiceUseCase>,
    get_entry_invoice: Arc<GetEntryInvoiceUseCase>,
    list_cards: Arc<ListCardUsageUseCase>,
    move_entry: Arc<MoveEntryUseCase>,
    pay: Arc<PayInvoiceUseCase>,
    undo: Arc<UndoPaymentUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let desk = InvoiceDesk::new(
        context.book_access(),
        context.entry_repository(),
        Arc::new(PostgresEntryListRepository::new(context.pool.clone())),
        Arc::new(PostgresInvoiceRepository::new(context.pool.clone())),
    );
    let state = InvoiceState {
        get: Arc::new(GetInvoiceUseCase::new(desk.clone())),
        get_entry_invoice: Arc::new(GetEntryInvoiceUseCase::new(desk.clone())),
        list_cards: Arc::new(ListCardUsageUseCase::new(desk.clone())),
        move_entry: Arc::new(MoveEntryUseCase::new(desk.clone())),
        pay: Arc::new(PayInvoiceUseCase::new(desk.clone())),
        undo: Arc::new(UndoPaymentUseCase::new(desk)),
    };
    Router::new()
        .route("/finance/books/{book_id}/cards", get(list_card_usage))
        .route(
            "/finance/books/{book_id}/cards/{id}/invoices/{closing_on}",
            get(get_invoice),
        )
        .route(
            "/finance/books/{book_id}/cards/{id}/invoices/{closing_on}/payments",
            post(pay_invoice),
        )
        .route(
            "/finance/books/{book_id}/cards/{id}/invoice-payments/{payment_id}",
            delete(undo_invoice_payment),
        )
        .route(
            "/finance/books/{book_id}/entries/{id}/invoice",
            get(get_entry_invoice).put(move_entry),
        )
        .with_state(state)
}

fn ids<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("invoice"))
}

fn closing_date(text: &str) -> Result<Date, UseCaseError> {
    Date::parse(text, format_description!("[year]-[month]-[day]"))
        .map_err(|_| UseCaseError::NotFound("invoice"))
}

fn today() -> Date {
    clock::business_date(clock::now())
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/cards",
    tag = "finance_invoice",
    operation_id = "listCardUsage",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The cards of the book, by name, with the limit used; never paginated", body = CardUsageListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
    )
)]
async fn list_card_usage(
    State(state): State<InvoiceState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CardUsageListResponse>, UseCaseError> {
    let request = ListCardUsageRequest {
        book_id: ids(path)?,
        today: today(),
    };
    let response = state.list_cards.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/cards/{id}/invoices/{closing_on}",
    tag = "finance_invoice",
    operation_id = "getInvoice",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path, description = "The card"), ("closing_on" = String, Path, format = Date)),
    responses(
        (status = 200, description = "OK", body = InvoiceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a card of a book this person can open, or closing_on is not a closing date of it", body = ErrorBody),
    )
)]
async fn get_invoice(
    State(state): State<InvoiceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
) -> Result<Json<InvoiceResponse>, UseCaseError> {
    let (book_id, card_id, closing_on) = ids(path)?;
    let request = GetInvoiceRequest {
        book_id,
        card_id,
        closing_on: closing_date(&closing_on)?,
        today: today(),
    };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/cards/{id}/invoices/{closing_on}/payments",
    tag = "finance_invoice",
    operation_id = "payInvoice",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path, description = "The card"), ("closing_on" = String, Path, format = Date)),
    request_body = PayInvoiceBody,
    responses(
        (status = 201, description = "Everything pending is settled; no entry is created and no date changes. The client makes action_id; repeating it gives the same payment and pays nothing", body = InvoicePaymentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an invoice of a book this person can open, or the payment of this action_id was undone", body = ErrorBody),
        (status = 409, description = "refused: still open, nothing pending, card removed, or the total changed, and the message says the new one. conflict: the card, the account or an entry changed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field: account, or date after today", body = ErrorBody),
    )
)]
async fn pay_invoice(
    State(state): State<InvoiceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    body: Result<Json<PayInvoiceBody>, JsonRejection>,
) -> Result<(StatusCode, Json<InvoicePaymentResponse>), UseCaseError> {
    let (book_id, card_id, closing_on) = ids(path)?;
    let closing_on = closing_date(&closing_on)?;
    let Json(body) = body?;
    let request = body.request((book_id, card_id), closing_on, today());
    let response = state.pay.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/cards/{id}/invoice-payments/{payment_id}",
    tag = "finance_invoice",
    operation_id = "undoInvoicePayment",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path, description = "The card"), ("payment_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The payment undone: exactly the entries it settled are pending again", body = InvoicePaymentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a payment of a book this person can open, or already undone", body = ErrorBody),
        (status = 409, description = "refused: the card was removed. conflict: something changed meanwhile", body = ErrorBody),
    )
)]
async fn undo_invoice_payment(
    State(state): State<InvoiceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<Json<InvoicePaymentResponse>, UseCaseError> {
    let (book_id, card_id, payment_id) = ids(path)?;
    let request = UndoPaymentRequest {
        book_id,
        card_id,
        payment_id,
    };
    let response = state.undo.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/entries/{id}/invoice",
    tag = "finance_invoice",
    operation_id = "getEntryInvoice",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = EntryInvoiceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a card entry of a book this person can open", body = ErrorBody),
    )
)]
async fn get_entry_invoice(
    State(state): State<InvoiceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<EntryInvoiceResponse>, UseCaseError> {
    let (book_id, entry_id) = ids(path)?;
    let request = GetEntryInvoiceRequest { book_id, entry_id };
    let response = state.get_entry_invoice.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/entries/{id}/invoice",
    tag = "finance_invoice",
    operation_id = "moveEntryToInvoice",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = MoveEntryBody,
    responses(
        (status = 200, description = "In the invoice that closes on closing_on: the one of its date, the one before or the next. The date of the entry stays; changing it, or the card, later undoes the move", body = EntryInvoiceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or a transfer with a book this person cannot open", body = ErrorBody),
        (status = 404, description = "Not a card entry of a book this person can open", body = ErrorBody),
        (status = 409, description = "refused: in a paid invoice, or the card was removed. conflict: something changed meanwhile", body = ErrorBody),
        (status = 422, description = "closing_on is another invoice", body = ErrorBody),
    )
)]
async fn move_entry(
    State(state): State<InvoiceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<MoveEntryBody>, JsonRejection>,
) -> Result<Json<EntryInvoiceResponse>, UseCaseError> {
    let (book_id, entry_id) = ids(path)?;
    let Json(body) = body?;
    let request = MoveEntryRequest {
        book_id,
        entry_id,
        closing_on: body.closing_on,
    };
    let response = state.move_entry.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}
