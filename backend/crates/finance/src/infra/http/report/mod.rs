mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    CashFlowResponse, GetCashFlowQuery, GetSummaryQuery, OpeningBalanceListResponse,
    OpeningBalanceResponse, RemoveOpeningBalanceQuery, SetOpeningBalanceBody, SummaryResponse,
};
use crate::application::usecases::report::get_cash_flow::{GetCashFlowRequest, GetCashFlowUseCase};
use crate::application::usecases::report::get_summary::{GetSummaryRequest, GetSummaryUseCase};
use crate::application::usecases::report::list_opening_balances::{
    ListOpeningBalancesRequest, ListOpeningBalancesUseCase,
};
use crate::application::usecases::report::remove_opening_balance::{
    RemoveOpeningBalanceRequest, RemoveOpeningBalanceUseCase,
};
use crate::application::usecases::report::set_opening_balance::{
    SetOpeningBalanceRequest, SetOpeningBalanceUseCase,
};
use crate::context::FinanceContext;
use crate::enterprise::value_objects::Month;
use crate::infra::database::PostgresReportRepository;

#[derive(OpenApi)]
#[openapi(paths(
    get_summary,
    get_cash_flow,
    list_opening_balances,
    set_opening_balance,
    remove_opening_balance
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ReportState {
    cash_flow: Arc<GetCashFlowUseCase>,
    list_openings: Arc<ListOpeningBalancesUseCase>,
    remove_opening: Arc<RemoveOpeningBalanceUseCase>,
    set_opening: Arc<SetOpeningBalanceUseCase>,
    summary: Arc<GetSummaryUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let access = context.book_access();
    let reports = Arc::new(PostgresReportRepository::new(context.pool.clone()));
    let state = ReportState {
        cash_flow: Arc::new(GetCashFlowUseCase::new(access.clone(), reports.clone())),
        list_openings: Arc::new(ListOpeningBalancesUseCase::new(
            access.clone(),
            reports.clone(),
        )),
        remove_opening: Arc::new(RemoveOpeningBalanceUseCase::new(
            access.clone(),
            reports.clone(),
        )),
        set_opening: Arc::new(SetOpeningBalanceUseCase::new(
            access.clone(),
            reports.clone(),
        )),
        summary: Arc::new(GetSummaryUseCase::new(access, reports)),
    };
    Router::new()
        .route("/finance/books/{book_id}/summary", get(get_summary))
        .route("/finance/books/{book_id}/cash-flow", get(get_cash_flow))
        .route(
            "/finance/books/{book_id}/opening-balances",
            get(list_opening_balances),
        )
        .route(
            "/finance/books/{book_id}/opening-balances/{year}",
            put(set_opening_balance).delete(remove_opening_balance),
        )
        .with_state(state)
}

fn found<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(path)| path)
        .map_err(|_| UseCaseError::NotFound("book"))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/summary",
    tag = "finance-report",
    operation_id = "getFinanceSummary",
    params(("book_id" = Uuid, Path), GetSummaryQuery),
    responses(
        (status = 200, description = "The month and its year. Amounts in cents, twice: counted is every entry that is not cancelled, settled is only what was settled. Groups come without a sign. categories has every group, the largest counted total first. has_entries is false while the book never had an entry", body = SummaryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
        (status = 422, description = "Invalid year or month", body = ErrorBody),
    )
)]
async fn get_summary(
    State(state): State<ReportState>,
    actor: Actor,
    book_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<GetSummaryQuery>, QueryRejection>,
) -> Result<Json<SummaryResponse>, UseCaseError> {
    let book_id = found(book_id)?;
    let Query(query) = query?;
    let request = GetSummaryRequest {
        book_id,
        month: Month::new(query.year, query.month)?,
    };
    let response = state.summary.handle(&actor, request).await?;
    Ok(Json(SummaryResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/cash-flow",
    tag = "finance-report",
    operation_id = "getFinanceCashFlow",
    params(("book_id" = Uuid, Path), GetCashFlowQuery),
    responses(
        (status = 200, description = "Totals per month and group, always January to December, in cents, made only of entries: unpaid charges and commissions to review are not here", body = CashFlowResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
        (status = 422, description = "Invalid year", body = ErrorBody),
    )
)]
async fn get_cash_flow(
    State(state): State<ReportState>,
    actor: Actor,
    book_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<GetCashFlowQuery>, QueryRejection>,
) -> Result<Json<CashFlowResponse>, UseCaseError> {
    let book_id = found(book_id)?;
    let Query(query) = query?;
    let request = GetCashFlowRequest {
        book_id,
        year: query.year,
    };
    let response = state.cash_flow.handle(&actor, request).await?;
    Ok(Json(CashFlowResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/opening-balances",
    tag = "finance-report",
    operation_id = "listFinanceOpeningBalances",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The balance in use on January 1st: of the current year and of every year with an entry or a typed balance, newest first; never paginated, one row per year. source says if it was typed, carried from the previous December or zero, with nothing before. version comes only when typed", body = OpeningBalanceListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
    )
)]
async fn list_opening_balances(
    State(state): State<ReportState>,
    actor: Actor,
    book_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<OpeningBalanceListResponse>, UseCaseError> {
    let request = ListOpeningBalancesRequest {
        book_id: found(book_id)?,
        today: clock::business_date(clock::now()),
    };
    let response = state.list_openings.handle(&actor, request).await?;
    Ok(Json(OpeningBalanceListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/opening-balances/{year}",
    tag = "finance-report",
    operation_id = "setFinanceOpeningBalance",
    params(("book_id" = Uuid, Path), ("year" = i32, Path)),
    request_body = SetOpeningBalanceBody,
    responses(
        (status = 200, description = "Typed. amount is in cents and may be negative; version is the one on the screen, null when the year has no typed balance", body = OpeningBalanceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Invalid year or amount", body = ErrorBody),
    )
)]
async fn set_opening_balance(
    State(state): State<ReportState>,
    actor: Actor,
    path: Result<Path<(Uuid, i32)>, PathRejection>,
    body: Result<Json<SetOpeningBalanceBody>, JsonRejection>,
) -> Result<Json<OpeningBalanceResponse>, UseCaseError> {
    let (book_id, year) = found(path)?;
    let Json(body) = body?;
    let request = SetOpeningBalanceRequest {
        book_id,
        year,
        amount_cents: body.amount,
        version: body.version,
    };
    let response = state.set_opening.handle(&actor, request).await?;
    Ok(Json(OpeningBalanceResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/opening-balances/{year}",
    tag = "finance-report",
    operation_id = "removeFinanceOpeningBalance",
    params(("book_id" = Uuid, Path), ("year" = i32, Path), RemoveOpeningBalanceQuery),
    responses(
        (status = 200, description = "Back to the calculated balance, which is the answer", body = OpeningBalanceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book, or the year has no typed balance", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Invalid version", body = ErrorBody),
    )
)]
async fn remove_opening_balance(
    State(state): State<ReportState>,
    actor: Actor,
    path: Result<Path<(Uuid, i32)>, PathRejection>,
    query: Result<Query<RemoveOpeningBalanceQuery>, QueryRejection>,
) -> Result<Json<OpeningBalanceResponse>, UseCaseError> {
    let (book_id, year) = found(path)?;
    let Query(query) = query?;
    let request = RemoveOpeningBalanceRequest {
        book_id,
        year,
        version: query.version,
    };
    let response = state.remove_opening.handle(&actor, request).await?;
    Ok(Json(OpeningBalanceResponse {
        data: response.data.into(),
    }))
}
