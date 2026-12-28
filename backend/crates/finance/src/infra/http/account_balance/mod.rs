mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use time::Date;
use time::macros::format_description;
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AccountBalanceCheckResponse, AccountBalanceResponse, AccountMoveListResponse,
    AccountMoveResponse, AccountWithBalanceListResponse, CheckAccountBalanceQuery,
    ListAccountMovesQuery, RegisterAccountMoveBody, RemoveAccountBalanceQuery,
    SetAccountBalanceBody,
};
use crate::application::usecases::account_balance::AccountBalanceDesk;
use crate::application::usecases::account_balance::check::{
    CheckAccountBalanceRequest, CheckAccountBalanceUseCase,
};
use crate::application::usecases::account_balance::list::{
    ListAccountBalancesRequest, ListAccountBalancesUseCase,
};
use crate::application::usecases::account_balance::list_moves::ListAccountMovesUseCase;
use crate::application::usecases::account_balance::register_move::RegisterAccountMoveUseCase;
use crate::application::usecases::account_balance::remove::{
    RemoveAccountBalanceRequest, RemoveAccountBalanceUseCase,
};
use crate::application::usecases::account_balance::remove_move::{
    RemoveAccountMoveRequest, RemoveAccountMoveUseCase,
};
use crate::application::usecases::account_balance::set::{
    SetAccountBalanceRequest, SetAccountBalanceUseCase,
};
use crate::context::FinanceContext;
use crate::infra::database::{PostgresAccountBalanceRepository, PostgresEntryListRepository};

#[derive(OpenApi)]
#[openapi(paths(
    list_account_balances,
    set_account_balance,
    remove_account_balance,
    check_account_balance,
    list_account_moves,
    register_account_move,
    remove_account_move
))]
pub struct ApiDoc;

#[derive(Clone)]
struct AccountBalanceState {
    check: Arc<CheckAccountBalanceUseCase>,
    list: Arc<ListAccountBalancesUseCase>,
    list_moves: Arc<ListAccountMovesUseCase>,
    register_move: Arc<RegisterAccountMoveUseCase>,
    remove: Arc<RemoveAccountBalanceUseCase>,
    remove_move: Arc<RemoveAccountMoveUseCase>,
    set: Arc<SetAccountBalanceUseCase>,
}

/// None of these exists while the balances are off.
pub fn router(context: &FinanceContext) -> Router {
    if !context.account_balances_enabled {
        return Router::new();
    }
    let desk = AccountBalanceDesk::new(
        context.book_access(),
        context.entry_repository(),
        Arc::new(PostgresEntryListRepository::new(context.pool.clone())),
        Arc::new(PostgresAccountBalanceRepository::new(context.pool.clone())),
    );
    let state = AccountBalanceState {
        check: Arc::new(CheckAccountBalanceUseCase::new(desk.clone())),
        list: Arc::new(ListAccountBalancesUseCase::new(desk.clone())),
        list_moves: Arc::new(ListAccountMovesUseCase::new(desk.clone())),
        register_move: Arc::new(RegisterAccountMoveUseCase::new(desk.clone())),
        remove: Arc::new(RemoveAccountBalanceUseCase::new(desk.clone())),
        remove_move: Arc::new(RemoveAccountMoveUseCase::new(desk.clone())),
        set: Arc::new(SetAccountBalanceUseCase::new(desk)),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/account-balances",
            get(list_account_balances),
        )
        .route(
            "/finance/books/{book_id}/accounts/{id}/balances/{date}",
            put(set_account_balance).delete(remove_account_balance),
        )
        .route(
            "/finance/books/{book_id}/accounts/{id}/balance-check",
            get(check_account_balance),
        )
        .route(
            "/finance/books/{book_id}/account-moves",
            get(list_account_moves).post(register_account_move),
        )
        .route(
            "/finance/books/{book_id}/account-moves/{id}",
            delete(remove_account_move),
        )
        .with_state(state)
}

fn ids<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("account"))
}

fn day(text: &str) -> Result<Date, UseCaseError> {
    Date::parse(text, format_description!("[year]-[month]-[day]"))
        .map_err(|_| UseCaseError::validation("date", "Informe uma data válida."))
}

fn today() -> Date {
    clock::business_date(clock::now())
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/account-balances",
    tag = "finance_account_balance",
    operation_id = "listAccountBalances",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The active accounts of the book, by name; never paginated. The routes of the balance of an account exist only with account_balances_enabled", body = AccountWithBalanceListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
    )
)]
async fn list_account_balances(
    State(state): State<AccountBalanceState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<AccountWithBalanceListResponse>, UseCaseError> {
    let request = ListAccountBalancesRequest {
        book_id: ids(path)?,
        today: today(),
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(AccountWithBalanceListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/accounts/{id}/balances/{date}",
    tag = "finance_account_balance",
    operation_id = "setAccountBalance",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path, description = "The account"), ("date" = String, Path, format = Date)),
    request_body = SetAccountBalanceBody,
    responses(
        (status = 200, description = "Typed. amount is in cents and may be negative; version is the one on the screen, null when the day has no typed balance. The same amount with the current version counts as typed now; without a version it writes nothing", body = AccountBalanceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an active account of a book this person can open", body = ErrorBody),
        (status = 409, description = "Someone else changed the balance of the day, or saved it first", body = ErrorBody),
        (status = 422, description = "Invalid amount, a day after today, or, without a version, a day that has another balance", body = ErrorBody),
    )
)]
async fn set_account_balance(
    State(state): State<AccountBalanceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    body: Result<Json<SetAccountBalanceBody>, JsonRejection>,
) -> Result<Json<AccountBalanceResponse>, UseCaseError> {
    let (book_id, account_id, date) = ids(path)?;
    let Json(body) = body?;
    let request = SetAccountBalanceRequest {
        book_id,
        account_id,
        date: day(&date)?,
        amount_cents: body.amount,
        version: body.version,
        today: today(),
    };
    let response = state.set.handle(&actor, request).await?;
    Ok(Json(AccountBalanceResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/accounts/{id}/balances/{date}",
    tag = "finance_account_balance",
    operation_id = "removeAccountBalance",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path, description = "The account"), ("date" = String, Path, format = Date), RemoveAccountBalanceQuery),
    responses(
        (status = 200, description = "The one that was removed. The balance now starts from the one before it, if any", body = AccountBalanceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an active account of a book this person can open, or the day has no typed balance", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Invalid day or version", body = ErrorBody),
    )
)]
async fn remove_account_balance(
    State(state): State<AccountBalanceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    query: Result<Query<RemoveAccountBalanceQuery>, QueryRejection>,
) -> Result<Json<AccountBalanceResponse>, UseCaseError> {
    let (book_id, account_id, date) = ids(path)?;
    let Query(query) = query?;
    let request = RemoveAccountBalanceRequest {
        book_id,
        account_id,
        date: day(&date)?,
        version: query.version,
    };
    let response = state.remove.handle(&actor, request).await?;
    Ok(Json(AccountBalanceResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/accounts/{id}/balance-check",
    tag = "finance_account_balance",
    operation_id = "checkAccountBalance",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path, description = "The account"), CheckAccountBalanceQuery),
    responses(
        (status = 200, description = "What the bank says at the end of date against what Imobflix expects. Nothing is written", body = AccountBalanceCheckResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an active account of a book this person can open", body = ErrorBody),
        (status = 422, description = "Invalid amount, a day after today, or no balance typed before that day", body = ErrorBody),
    )
)]
async fn check_account_balance(
    State(state): State<AccountBalanceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<CheckAccountBalanceQuery>, QueryRejection>,
) -> Result<Json<AccountBalanceCheckResponse>, UseCaseError> {
    let (book_id, account_id) = ids(path)?;
    let Query(query) = query?;
    let request = CheckAccountBalanceRequest {
        book_id,
        account_id,
        date: query.date,
        amount_cents: query.amount,
        today: today(),
    };
    let response = state.check.handle(&actor, request).await?;
    Ok(Json(AccountBalanceCheckResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/account-moves",
    tag = "finance_account_balance",
    operation_id = "listAccountMoves",
    params(("book_id" = Uuid, Path), ListAccountMovesQuery),
    responses(
        (status = 200, description = "Newest first", body = AccountMoveListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_account_moves(
    State(state): State<AccountBalanceState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListAccountMovesQuery>, QueryRejection>,
) -> Result<Json<AccountMoveListResponse>, UseCaseError> {
    let book_id = ids(path)?;
    let Query(query) = query?;
    let response = state
        .list_moves
        .handle(&actor, query.request(book_id)?)
        .await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/account-moves",
    tag = "finance_account_balance",
    operation_id = "registerAccountMove",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterAccountMoveBody,
    responses(
        (status = 201, description = "sender and receiver are accounts of this book. The client makes action_id; repeating it gives the same movement and creates nothing", body = AccountMoveResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open, or the movement of this action_id was removed", body = ErrorBody),
        (status = 409, description = "An account was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, the same account twice (field receiver), or a day after today", body = ErrorBody),
    )
)]
async fn register_account_move(
    State(state): State<AccountBalanceState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterAccountMoveBody>, JsonRejection>,
) -> Result<(StatusCode, Json<AccountMoveResponse>), UseCaseError> {
    let book_id = ids(path)?;
    let Json(body) = body?;
    let request = body.request(book_id, today())?;
    let response = state.register_move.handle(&actor, request).await?;
    Ok((
        StatusCode::CREATED,
        Json(AccountMoveResponse {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/account-moves/{id}",
    tag = "finance_account_balance",
    operation_id = "removeAccountMove",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The movement that was removed", body = AccountMoveResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a movement of a book this person can open", body = ErrorBody),
        (status = 409, description = "Someone else removed it first", body = ErrorBody),
    )
)]
async fn remove_account_move(
    State(state): State<AccountBalanceState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<AccountMoveResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let request = RemoveAccountMoveRequest { book_id, id };
    let response = state.remove_move.handle(&actor, request).await?;
    Ok(Json(AccountMoveResponse {
        data: response.data.into(),
    }))
}
