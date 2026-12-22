mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    LoanListResponse, LoanPaymentsResponse, LoanResponse, PayLoanBody, RegisterLoanBody,
    UpdateLoanBody,
};
use super::position::{PositionState, RemovePositionQuery, desk, found};
use crate::application::usecases::loan::LoanDesk;
use crate::application::usecases::loan::list::{ListLoansRequest, ListLoansUseCase};
use crate::application::usecases::loan::list_payments::{
    ListLoanPaymentsRequest, ListLoanPaymentsUseCase,
};
use crate::application::usecases::loan::pay::PayLoanUseCase;
use crate::application::usecases::loan::undo_payment::{
    UndoLoanPaymentRequest, UndoLoanPaymentUseCase,
};
use crate::context::FinanceContext;
use crate::enterprise::entities::LoanData;
use crate::infra::database::PostgresLoanPaymentRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_loans,
    register_loan,
    update_loan,
    remove_loan,
    list_loan_payments,
    pay_loan,
    undo_loan_payment
))]
pub struct ApiDoc;

#[derive(Clone)]
struct LoanState {
    list: Arc<ListLoansUseCase>,
    list_payments: Arc<ListLoanPaymentsUseCase>,
    pay: Arc<PayLoanUseCase>,
    records: PositionState<LoanData>,
    undo_payment: Arc<UndoLoanPaymentUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let loan_desk = LoanDesk {
        positions: desk(context),
        payment_repository: Arc::new(PostgresLoanPaymentRepository::new(context.pool.clone())),
    };
    let state = LoanState {
        list: Arc::new(ListLoansUseCase::new(loan_desk.clone())),
        list_payments: Arc::new(ListLoanPaymentsUseCase::new(loan_desk.clone())),
        pay: Arc::new(PayLoanUseCase::new(loan_desk.clone())),
        records: PositionState::new(context),
        undo_payment: Arc::new(UndoLoanPaymentUseCase::new(loan_desk)),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/loans",
            get(list_loans).post(register_loan),
        )
        .route(
            "/finance/books/{book_id}/loans/{id}",
            put(update_loan).delete(remove_loan),
        )
        .route(
            "/finance/books/{book_id}/loans/{id}/payments",
            get(list_loan_payments).post(pay_loan),
        )
        .route(
            "/finance/books/{book_id}/loans/{id}/payments/{payment_id}",
            delete(undo_loan_payment),
        )
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/loans",
    tag = "finance_loan",
    operation_id = "listFinanceLoans",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The oldest first, the paid-off ones included, never paginated (500 at most). total is the sum of what is outstanding, in cents", body = LoanListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
    )
)]
async fn list_loans(
    State(state): State<LoanState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<LoanListResponse>, UseCaseError> {
    let request = ListLoansRequest {
        book_id: found(path)?,
    };
    Ok(Json(state.list.handle(&actor, request).await?.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/loans",
    tag = "finance_loan",
    operation_id = "registerFinanceLoan",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterLoanBody,
    responses(
        (status = 201, description = "Registered; the same action_id again answers the first one", body = LoanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 409, description = "The book was removed meanwhile, or it already has 500 (refused)", body = ErrorBody),
        (status = 422, description = "Invalid field, or more paid than the total (field paid_installments)", body = ErrorBody),
    )
)]
async fn register_loan(
    State(state): State<LoanState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterLoanBody>, JsonRejection>,
) -> Result<(StatusCode, Json<LoanResponse>), UseCaseError> {
    let book_id = found(path)?;
    let Json(body) = body?;
    let action_id = body.action_id;
    let records = &state.records;
    let saved = records
        .register(&actor, book_id, action_id, body.data()?)
        .await?;
    Ok((StatusCode::CREATED, Json((&saved.record).into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/loans/{id}",
    tag = "finance_loan",
    operation_id = "updateFinanceLoan",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateLoanBody,
    responses(
        (status = 200, description = "Saved; external_reference stays as it was", body = LoanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version, or fewer paid than the last installment recorded (refused)", body = ErrorBody),
        (status = 422, description = "Invalid field, one left out, or more paid than the total (field paid_installments)", body = ErrorBody),
    )
)]
async fn update_loan(
    State(state): State<LoanState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateLoanBody>, JsonRejection>,
) -> Result<Json<LoanResponse>, UseCaseError> {
    let ids = found(path)?;
    let Json(body) = body?;
    let version = body.version;
    let records = &state.records;
    let saved = records.update(&actor, ids, version, body.data()?).await?;
    Ok(Json((&saved.record).into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/loans/{id}",
    tag = "finance_loan",
    operation_id = "removeFinanceLoan",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path), RemovePositionQuery),
    responses(
        (status = 200, description = "Removed", body = LoanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version, or it has installments recorded (refused)", body = ErrorBody),
        (status = 422, description = "No version", body = ErrorBody),
    )
)]
async fn remove_loan(
    State(state): State<LoanState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<RemovePositionQuery>, QueryRejection>,
) -> Result<Json<LoanResponse>, UseCaseError> {
    let ids = found(path)?;
    let Query(query) = query?;
    let removed = state.records.remove(&actor, ids, query.version).await?;
    Ok(Json((&removed.record).into()))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/loans/{id}/payments",
    tag = "finance_loan",
    operation_id = "listFinanceLoanPayments",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The last 5 installments recorded here, the last one first. Only the first can be undone", body = LoanPaymentsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
    )
)]
async fn list_loan_payments(
    State(state): State<LoanState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<LoanPaymentsResponse>, UseCaseError> {
    let (book_id, loan_id) = found(path)?;
    let request = ListLoanPaymentsRequest { book_id, loan_id };
    let response = state.list_payments.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/loans/{id}/payments",
    tag = "finance_loan",
    operation_id = "payFinanceLoan",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = PayLoanBody,
    responses(
        (status = 201, description = "The expense was created, settled, and one installment counted; the loan as it is now", body = LoanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "This installment was already recorded (refused), or it is not the next one, or the loan changed meanwhile (conflict)", body = ErrorBody),
        (status = 422, description = "Invalid field, or a category that is not an expense of this book (field category)", body = ErrorBody),
    )
)]
async fn pay_loan(
    State(state): State<LoanState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<PayLoanBody>, JsonRejection>,
) -> Result<(StatusCode, Json<LoanResponse>), UseCaseError> {
    let (book_id, loan_id) = found(path)?;
    let Json(body) = body?;
    let request = body.request(book_id, loan_id)?;
    let loan = state.pay.handle(&actor, request).await?.data;
    Ok((StatusCode::CREATED, Json((&loan).into())))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/loans/{id}/payments/{payment_id}",
    tag = "finance_loan",
    operation_id = "undoFinanceLoanPayment",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path), ("payment_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The expense was removed and the installment is due again; the loan as it is now", body = LoanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such loan in a book of this person, or nothing recorded", body = ErrorBody),
        (status = 409, description = "It is not the last one, the paid count was changed by hand since, or the expense is paired with another book (refused); or the loan changed meanwhile (conflict)", body = ErrorBody),
    )
)]
async fn undo_loan_payment(
    State(state): State<LoanState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<Json<LoanResponse>, UseCaseError> {
    let (book_id, loan_id, payment_id) = found(path)?;
    let request = UndoLoanPaymentRequest {
        book_id,
        loan_id,
        payment_id,
    };
    let loan = state.undo_payment.handle(&actor, request).await?.data;
    Ok(Json((&loan).into()))
}
