mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{ReserveResponse, SetReserveGoalBody};
use crate::application::usecases::reserve::get::{GetReserveRequest, GetReserveUseCase};
use crate::application::usecases::reserve::set_goal::{
    SetReserveGoalRequest, SetReserveGoalUseCase,
};
use crate::context::FinanceContext;
use crate::infra::database::PostgresReserveRepository;

#[derive(OpenApi)]
#[openapi(paths(get_reserve, set_reserve_goal))]
pub struct ApiDoc;

#[derive(Clone)]
struct ReserveState {
    get: Arc<GetReserveUseCase>,
    set_goal: Arc<SetReserveGoalUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let access = context.book_access();
    let reserves = Arc::new(PostgresReserveRepository::new(context.pool.clone()));
    let state = ReserveState {
        get: Arc::new(GetReserveUseCase::new(access.clone(), reserves.clone())),
        set_goal: Arc::new(SetReserveGoalUseCase::new(access, reserves)),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/reserve",
            get(get_reserve).put(set_reserve_goal),
        )
        .with_state(state)
}

fn found(book_id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    book_id
        .map(|Path(book_id)| book_id)
        .map_err(|_| UseCaseError::NotFound("book"))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/reserve",
    tag = "finance-reserve",
    operation_id = "getFinanceReserve",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Today. Amounts in cents. saved is the low risk investments minus the low risk redemptions, settled and dated up to today, never below zero. months is the goal, 6 with version null while nobody typed it. target is null while it cannot be calculated, and missing_target says why: no_complete_month since the first expense, or no_recent_expense in the last 12. In it, amount is the goal, complete_months (1 to 12) says how many months formed average_expense, percentage is cut to one decimal place and covered_months is rounded down to half a month", body = ReserveResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
    )
)]
async fn get_reserve(
    State(state): State<ReserveState>,
    actor: Actor,
    book_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ReserveResponse>, UseCaseError> {
    let request = GetReserveRequest {
        book_id: found(book_id)?,
        today: clock::business_date(clock::now()),
    };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(ReserveResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/reserve",
    tag = "finance-reserve",
    operation_id = "setFinanceReserveGoal",
    params(("book_id" = Uuid, Path)),
    request_body = SetReserveGoalBody,
    responses(
        (status = 200, description = "The reserve with the new goal. version is the one on the screen, null while nobody typed a goal", body = ReserveResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without finance:access or no workspace yet", body = ErrorBody),
        (status = 404, description = "The person cannot open this book", body = ErrorBody),
        (status = 409, description = "Someone else saved it first: reload", body = ErrorBody),
        (status = 422, description = "months is not from 1 to 60", body = ErrorBody),
    )
)]
async fn set_reserve_goal(
    State(state): State<ReserveState>,
    actor: Actor,
    book_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SetReserveGoalBody>, JsonRejection>,
) -> Result<Json<ReserveResponse>, UseCaseError> {
    let book_id = found(book_id)?;
    let Json(body) = body?;
    let request = SetReserveGoalRequest {
        book_id,
        months: body.months,
        version: body.version,
        today: clock::business_date(clock::now()),
    };
    let response = state.set_goal.handle(&actor, request).await?;
    Ok(Json(ReserveResponse {
        data: response.data.into(),
    }))
}
