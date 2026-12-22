mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    CardDebtListResponse, CardDebtResponse, PayoffSimulationResponse, RegisterCardDebtBody,
    SimulatePayoffQuery, UpdateCardDebtBody,
};
use super::position::{PositionState, RemovePositionQuery, desk, found};
use crate::application::usecases::card_debt::list::{ListCardDebtsRequest, ListCardDebtsUseCase};
use crate::application::usecases::card_debt::simulate_payoff::{
    SimulatePayoffRequest, SimulatePayoffUseCase,
};
use crate::context::FinanceContext;
use crate::enterprise::entities::CardDebtData;
use crate::enterprise::value_objects::Month;

#[derive(OpenApi)]
#[openapi(paths(
    list_card_debts,
    register_card_debt,
    update_card_debt,
    remove_card_debt,
    simulate_payoff
))]
pub struct ApiDoc;

#[derive(Clone)]
struct CardDebtState {
    list: Arc<ListCardDebtsUseCase>,
    records: PositionState<CardDebtData>,
    simulate: Arc<SimulatePayoffUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let state = CardDebtState {
        list: Arc::new(ListCardDebtsUseCase::new(desk(context))),
        records: PositionState::new(context),
        simulate: Arc::new(SimulatePayoffUseCase::new(desk(context))),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/card-debts",
            get(list_card_debts).post(register_card_debt),
        )
        .route(
            "/finance/books/{book_id}/card-debts/{id}",
            put(update_card_debt).delete(remove_card_debt),
        )
        .route(
            "/finance/books/{book_id}/payoff-simulation",
            get(simulate_payoff),
        )
        .with_state(state)
}

fn this_month() -> Month {
    Month::of(clock::business_date(clock::now()))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/card-debts",
    tag = "finance_card_debt",
    operation_id = "listFinanceCardDebts",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "In payment order: highest rate, then lowest balance, then the oldest. Never paginated (500 at most). plan is the payoff without an extra. total is the sum of the balances, in cents", body = CardDebtListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
    )
)]
async fn list_card_debts(
    State(state): State<CardDebtState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CardDebtListResponse>, UseCaseError> {
    let request = ListCardDebtsRequest {
        book_id: found(path)?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(CardDebtListResponse::new(response, this_month())))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/card-debts",
    tag = "finance_card_debt",
    operation_id = "registerFinanceCardDebt",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterCardDebtBody,
    responses(
        (status = 201, description = "Registered; the same action_id again answers the first one", body = CardDebtResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 409, description = "The book or the card was removed meanwhile, or the book already has 500 (refused)", body = ErrorBody),
        (status = 422, description = "Invalid field, or a card of another book (field card)", body = ErrorBody),
    )
)]
async fn register_card_debt(
    State(state): State<CardDebtState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterCardDebtBody>, JsonRejection>,
) -> Result<(StatusCode, Json<CardDebtResponse>), UseCaseError> {
    let book_id = found(path)?;
    let Json(body) = body?;
    let action_id = body.action_id;
    let records = &state.records;
    let saved = records
        .register(&actor, book_id, action_id, body.data()?)
        .await?;
    Ok((StatusCode::CREATED, Json(saved.into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/card-debts/{id}",
    tag = "finance_card_debt",
    operation_id = "updateFinanceCardDebt",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateCardDebtBody,
    responses(
        (status = 200, description = "Saved; external_reference stays as it was, and a removed card may stay", body = CardDebtResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version, or the new card was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, one left out, or a card of another book (field card)", body = ErrorBody),
    )
)]
async fn update_card_debt(
    State(state): State<CardDebtState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateCardDebtBody>, JsonRejection>,
) -> Result<Json<CardDebtResponse>, UseCaseError> {
    let ids = found(path)?;
    let Json(body) = body?;
    let version = body.version;
    let records = &state.records;
    let saved = records.update(&actor, ids, version, body.data()?).await?;
    Ok(Json(saved.into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/card-debts/{id}",
    tag = "finance_card_debt",
    operation_id = "removeFinanceCardDebt",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path), RemovePositionQuery),
    responses(
        (status = 200, description = "Removed; no entry changes", body = CardDebtResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version", body = ErrorBody),
        (status = 422, description = "No version", body = ErrorBody),
    )
)]
async fn remove_card_debt(
    State(state): State<CardDebtState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<RemovePositionQuery>, QueryRejection>,
) -> Result<Json<CardDebtResponse>, UseCaseError> {
    let ids = found(path)?;
    let Query(query) = query?;
    let removed = state.records.remove(&actor, ids, query.version).await?;
    Ok(Json(removed.into()))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/payoff-simulation",
    tag = "finance_card_debt",
    operation_id = "simulateFinancePayoff",
    params(("book_id" = Uuid, Path), SimulatePayoffQuery),
    responses(
        (status = 200, description = "The plan with the extra of each month, in cents, and without it. Nothing is saved", body = PayoffSimulationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 422, description = "Invalid extra", body = ErrorBody),
    )
)]
async fn simulate_payoff(
    State(state): State<CardDebtState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<SimulatePayoffQuery>, QueryRejection>,
) -> Result<Json<PayoffSimulationResponse>, UseCaseError> {
    let book_id = found(path)?;
    let Query(query) = query?;
    let request = SimulatePayoffRequest {
        book_id,
        extra: query.extra,
    };
    let simulation = state.simulate.handle(&actor, request).await?.data;
    Ok(Json(PayoffSimulationResponse::new(
        &simulation,
        this_month(),
    )))
}
