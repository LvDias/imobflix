mod dto;

use std::sync::Arc;

use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::ArrivalResponse;
use super::contact::contact_id;
use crate::application::repositories::traits::ArrivalStep;
use crate::application::usecases::departure::arrival_card::{
    GetArrivalUseCase, MarkArrivalUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::PostgresArrivalCardRepository;

#[derive(OpenApi)]
#[openapi(paths(get_arrival, mark_arrival_told, mark_arrival_reviewed))]
pub struct ApiDoc;

#[derive(Clone)]
struct ArrivalState {
    get: Arc<GetArrivalUseCase>,
    mark: Arc<MarkArrivalUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let arrivals = Arc::new(PostgresArrivalCardRepository::new(context.pool.clone()));
    Router::new()
        .route("/contacts/{id}/arrival", get(get_arrival))
        .route("/contacts/{id}/arrival/told", post(mark_arrival_told))
        .route(
            "/contacts/{id}/arrival/reviewed",
            post(mark_arrival_reviewed),
        )
        .with_state(ArrivalState {
            get: Arc::new(GetArrivalUseCase {
                arrivals: arrivals.clone(),
            }),
            mark: Arc::new(MarkArrivalUseCase { arrivals }),
        })
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/arrival",
    tag = "contact",
    operation_id = "getArrival",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "data is null when the contact did not arrive from an agency", body = ArrivalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:read", body = ErrorBody),
        (status = 404, description = "Not found, or not visible to this person", body = ErrorBody),
    )
)]
async fn get_arrival(
    State(state): State<ArrivalState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ArrivalResponse>, UseCaseError> {
    let response = state.get.handle(&actor, contact_id(id)?).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/arrival/told",
    tag = "contact",
    operation_id = "markArrivalTold",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "The broker told the customer who has their data now. The first time stays"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:write", body = ErrorBody),
        (status = 404, description = "Not found, not visible to this person, or did not arrive from an agency", body = ErrorBody),
    )
)]
async fn mark_arrival_told(
    State(state): State<ArrivalState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let mark = state
        .mark
        .handle(&actor, contact_id(id)?, ArrivalStep::Told);
    mark.await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/arrival/reviewed",
    tag = "contact",
    operation_id = "markArrivalReviewed",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "The broker checked the rest. The first time stays"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:write", body = ErrorBody),
        (status = 404, description = "Not found, not visible to this person, or did not arrive from an agency", body = ErrorBody),
    )
)]
async fn mark_arrival_reviewed(
    State(state): State<ArrivalState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let id = contact_id(id)?;
    let mark = state.mark.handle(&actor, id, ArrivalStep::Reviewed);
    mark.await?;
    Ok(StatusCode::NO_CONTENT)
}
