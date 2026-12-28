mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{CloseDealBody, CloseDealErrorBody, LoseDealBody, ReopenDealBody};
use super::deal::deal_id;
use super::deal::dto::{MissingToCloseDto, SavedDealResponse};
use crate::application::usecases::closing::close::{CloseDealUseCase, ClosingAttempt};
use crate::application::usecases::closing::lose::LoseDealUseCase;
use crate::application::usecases::closing::reopen::ReopenDealUseCase;
use crate::context::CustomersContext;
use crate::infra::database::{PostgresDealQuery, PostgresDealRepository, PostgresStageRepository};

#[derive(OpenApi)]
#[openapi(paths(close_deal, lose_deal, reopen_deal))]
pub struct ApiDoc;

#[derive(Clone)]
struct ClosingState {
    close: Arc<CloseDealUseCase>,
    lose: Arc<LoseDealUseCase>,
    reopen: Arc<ReopenDealUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let pool = &context.pool;
    let stages = Arc::new(PostgresStageRepository::new(
        pool.clone(),
        context.rent_funnel_enabled,
    ));
    let deals = Arc::new(PostgresDealRepository::new(
        pool.clone(),
        context.encryption.clone(),
        context.property_lock.clone(),
        context.properties.clone(),
    ));
    let query = Arc::new(PostgresDealQuery::new(
        pool.clone(),
        context.properties.clone(),
        context.property_lock.clone(),
    ));
    Router::new()
        .route("/deals/{id}/close", post(close_deal))
        .route("/deals/{id}/lose", post(lose_deal))
        .route("/deals/{id}/reopen", post(reopen_deal))
        .with_state(ClosingState {
            close: Arc::new(CloseDealUseCase::new(
                stages.clone(),
                deals.clone(),
                query,
                context.members.clone(),
            )),
            lose: Arc::new(LoseDealUseCase::new(stages.clone(), deals.clone())),
            reopen: Arc::new(ReopenDealUseCase::new(stages, deals)),
        })
}

#[utoipa::path(
    post,
    path = "/deals/{id}/close",
    tag = "deal",
    operation_id = "closeDeal",
    params(("id" = Uuid, Path)),
    request_body = CloseDealBody,
    responses(
        (status = 200, description = "Closed, at the top of the closed stage, with the new version", body = SavedDealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No deal:close or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: the deal or the data of who buys changed meanwhile, or the closing already arrived; refused: it is already closed, or lost, or a broker left and the term of the hold passed", body = ErrorBody),
        (status = 422, description = "closing_incomplete, with everything that is missing by deal and by contact, an invalid field, or a rental sent with title, value or fee", body = CloseDealErrorBody),
    )
)]
async fn close_deal(
    State(state): State<ClosingState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<CloseDealBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let id = deal_id(id)?;
    let Json(body) = body?;
    let response = state.close.handle(&actor, body.into_request(id)?).await?;
    Ok(match response.data {
        ClosingAttempt::Closed(deal) => Json(SavedDealResponse::from(*deal)).into_response(),
        ClosingAttempt::Incomplete(missing) => {
            let body = CloseDealErrorBody::from(MissingToCloseDto::from(missing));
            (StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response()
        }
    })
}

#[utoipa::path(
    post,
    path = "/deals/{id}/lose",
    tag = "deal",
    operation_id = "loseDeal",
    params(("id" = Uuid, Path)),
    request_body = LoseDealBody,
    responses(
        (status = 200, description = "Lost, at the top of the lost stage, with the new version; placeDeal takes it back to an open stage", body = SavedDealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: changed by someone else meanwhile; refused: it is closed, or already lost", body = ErrorBody),
        (status = 422, description = "No reason, no text for the reason other, or a customer who leaves without the confirmation", body = ErrorBody),
    )
)]
async fn lose_deal(
    State(state): State<ClosingState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<LoseDealBody>, JsonRejection>,
) -> Result<Json<SavedDealResponse>, UseCaseError> {
    let id = deal_id(id)?;
    let Json(body) = body?;
    let response = state.lose.handle(&actor, body.into_request(id)).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/deals/{id}/reopen",
    tag = "deal",
    operation_id = "reopenDeal",
    params(("id" = Uuid, Path)),
    request_body = ReopenDealBody,
    responses(
        (status = 200, description = "Open again, at the top of the chosen stage, with the new version", body = SavedDealResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No deal:close or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: changed by someone else meanwhile; refused: it is not closed", body = ErrorBody),
        (status = 422, description = "No reason, or a stage that is not open or is of the other funnel", body = ErrorBody),
    )
)]
async fn reopen_deal(
    State(state): State<ClosingState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ReopenDealBody>, JsonRejection>,
) -> Result<Json<SavedDealResponse>, UseCaseError> {
    let id = deal_id(id)?;
    let Json(body) = body?;
    let response = state.reopen.handle(&actor, body.into_request(id)).await?;
    Ok(Json(response.data.into()))
}

#[cfg(test)]
mod tests;
