mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    BudgetMonthResponse, BudgetResponse, ListBudgetsQuery, RegisterBudgetBody, RemoveBudgetQuery,
    UpdateBudgetBody,
};
use crate::application::usecases::budget::list::{ListBudgetsRequest, ListBudgetsUseCase};
use crate::application::usecases::budget::register::{
    RegisterBudgetRequest, RegisterBudgetUseCase,
};
use crate::application::usecases::budget::remove::{RemoveBudgetRequest, RemoveBudgetUseCase};
use crate::application::usecases::budget::update::{UpdateBudgetRequest, UpdateBudgetUseCase};
use crate::context::FinanceContext;
use crate::enterprise::value_objects::{Amount, Month};
use crate::infra::database::PostgresBudgetRepository;

#[derive(OpenApi)]
#[openapi(paths(list_budgets, register_budget, update_budget, remove_budget))]
pub struct ApiDoc;

#[derive(Clone)]
struct BudgetState {
    list: Arc<ListBudgetsUseCase>,
    register: Arc<RegisterBudgetUseCase>,
    remove: Arc<RemoveBudgetUseCase>,
    update: Arc<UpdateBudgetUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let access = context.book_access();
    let budgets = Arc::new(PostgresBudgetRepository::new(context.pool.clone()));
    let state = BudgetState {
        list: Arc::new(ListBudgetsUseCase::new(access.clone(), budgets.clone())),
        register: Arc::new(RegisterBudgetUseCase::new(
            access.clone(),
            context.entry_repository(),
            budgets.clone(),
        )),
        remove: Arc::new(RemoveBudgetUseCase::new(access.clone(), budgets.clone())),
        update: Arc::new(UpdateBudgetUseCase::new(access, budgets)),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/budgets",
            get(list_budgets).post(register_budget),
        )
        .route(
            "/finance/books/{book_id}/budgets/{id}",
            put(update_budget).delete(remove_budget),
        )
        .with_state(state)
}

fn found<T>(path: Result<Path<T>, PathRejection>, what: &'static str) -> Result<T, UseCaseError> {
    path.map(|Path(path)| path)
        .map_err(|_| UseCaseError::NotFound(what))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/budgets",
    tag = "finance-budget",
    operation_id = "listFinanceBudgets",
    params(("book_id" = Uuid, Path), ListBudgetsQuery),
    responses(
        (status = 200, description = "The goals in force in the month, the highest percentage first, never paginated: one per category. Amounts in cents. amount is the limit; counted is every entry that is not cancelled and decides the status; settled is only what was settled. next_change_month (YYYY-MM) is the first later month with an amount of its own, even an equal one, or in which the goal ends, null when there is none. remaining is negative by the excess. percentage is cut to one decimal place. The outer amount and counted add up the categories with a goal. without_budget has the categories with spending and no goal; one removed cannot receive a goal", body = BudgetMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
        (status = 422, description = "Invalid year or month", body = ErrorBody),
    )
)]
async fn list_budgets(
    State(state): State<BudgetState>,
    actor: Actor,
    book_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListBudgetsQuery>, QueryRejection>,
) -> Result<Json<BudgetMonthResponse>, UseCaseError> {
    let book_id = found(book_id, "book")?;
    let Query(query) = query?;
    let request = ListBudgetsRequest {
        book_id,
        month: Month::new(query.year, query.month)?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(BudgetMonthResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/budgets",
    tag = "finance-budget",
    operation_id = "registerFinanceBudget",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterBudgetBody,
    responses(
        (status = 201, description = "In force from the month on, until changed. Repeating it with the same amount writes nothing", body = BudgetResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
        (status = 409, description = "The category already has a goal in this month, or something changed meanwhile: reload", body = ErrorBody),
        (status = 422, description = "Invalid field, or a category that is not an active expense category of this book", body = ErrorBody),
    )
)]
async fn register_budget(
    State(state): State<BudgetState>,
    actor: Actor,
    book_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterBudgetBody>, JsonRejection>,
) -> Result<(StatusCode, Json<BudgetResponse>), UseCaseError> {
    let book_id = found(book_id, "book")?;
    let Json(body) = body?;
    let request = RegisterBudgetRequest {
        book_id,
        category_id: body.category,
        month: Month::new(body.year, body.month)?,
        amount: Amount::new("amount", body.amount)?,
        external_reference: body.external_reference,
    };
    let response = state.register.handle(&actor, request).await?;
    let data = (&response.data).into();
    Ok((StatusCode::CREATED, Json(BudgetResponse { data })))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/budgets/{id}",
    tag = "finance-budget",
    operation_id = "updateFinanceBudget",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateBudgetBody,
    responses(
        (status = 200, description = "The new amount holds from the month on. Previous months keep theirs, and so does a later month that already had its own change", body = BudgetResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not in a book the person can open, or no goal in this month", body = ErrorBody),
        (status = 409, description = "Someone else changed it first: reload", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn update_budget(
    State(state): State<BudgetState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateBudgetBody>, JsonRejection>,
) -> Result<Json<BudgetResponse>, UseCaseError> {
    let (book_id, id) = found(path, "budget")?;
    let Json(body) = body?;
    let request = UpdateBudgetRequest {
        book_id,
        id,
        version: body.version,
        month: Month::new(body.year, body.month)?,
        amount: Amount::new("amount", body.amount)?,
    };
    let response = state.update.handle(&actor, request).await?;
    let data = (&response.data).into();
    Ok(Json(BudgetResponse { data }))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/budgets/{id}",
    tag = "finance-budget",
    operation_id = "removeFinanceBudget",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path), RemoveBudgetQuery),
    responses(
        (status = 200, description = "Ended from the month on, later changes included. Previous months keep their goal", body = BudgetResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not in a book the person can open, or no goal in this month", body = ErrorBody),
        (status = 409, description = "Someone else changed it first: reload", body = ErrorBody),
        (status = 422, description = "Invalid version, year or month", body = ErrorBody),
    )
)]
async fn remove_budget(
    State(state): State<BudgetState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<RemoveBudgetQuery>, QueryRejection>,
) -> Result<Json<BudgetResponse>, UseCaseError> {
    let (book_id, id) = found(path, "budget")?;
    let Query(query) = query?;
    let request = RemoveBudgetRequest {
        book_id,
        id,
        version: query.version,
        month: Month::new(query.year, query.month)?,
    };
    let response = state.remove.handle(&actor, request).await?;
    let data = (&response.data).into();
    Ok(Json(BudgetResponse { data }))
}
