pub mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

pub use self::dto::DealLinkDto;
use self::dto::{
    ActivityResponse, RegisterActivityBody, TimelineQuery, TimelineResponse, UpdateActivityBody,
};
use crate::application::usecases::activity::list_timeline::ListTimelineUseCase;
use crate::application::usecases::activity::register::RegisterActivityUseCase;
use crate::application::usecases::activity::remove::{
    RemoveActivityRequest, RemoveActivityUseCase,
};
use crate::application::usecases::activity::update::{
    UpdateActivityRequest, UpdateActivityUseCase,
};
use crate::context::CustomersContext;
use crate::enterprise::entities::ActivityTarget;
use crate::infra::database::PostgresActivityRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_contact_timeline,
    list_deal_timeline,
    register_activity,
    update_activity,
    remove_activity
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ActivityState {
    list_timeline: Arc<ListTimelineUseCase>,
    register: Arc<RegisterActivityUseCase>,
    update: Arc<UpdateActivityUseCase>,
    remove: Arc<RemoveActivityUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let activities = Arc::new(PostgresActivityRepository::new(context.pool.clone()));
    let state = ActivityState {
        list_timeline: Arc::new(ListTimelineUseCase::new(
            activities.clone(),
            context.members.clone(),
        )),
        register: Arc::new(RegisterActivityUseCase::new(activities.clone())),
        update: Arc::new(UpdateActivityUseCase::new(activities.clone())),
        remove: Arc::new(RemoveActivityUseCase::new(activities)),
    };
    Router::new()
        .route("/contacts/{id}/timeline", get(list_contact_timeline))
        .route("/deals/{id}/timeline", get(list_deal_timeline))
        .route("/activities", post(register_activity))
        .route(
            "/activities/{id}",
            put(update_activity).delete(remove_activity),
        )
        .with_state(state)
}

async fn timeline(
    state: ActivityState,
    actor: Actor,
    target: ActivityTarget,
    query: Result<Query<TimelineQuery>, QueryRejection>,
) -> Result<Json<TimelineResponse>, UseCaseError> {
    let Query(query) = query?;
    let response = state
        .list_timeline
        .handle(&actor, query.about(target)?)
        .await?;
    Ok(Json(TimelineResponse::new(response.data, response.meta)))
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/timeline",
    tag = "activity",
    operation_id = "listContactTimeline",
    params(("id" = Uuid, Path), TimelineQuery),
    responses(
        (status = 200, description = "What happened to the contact and to its deals, newest first", body = TimelineResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Contact not found in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_contact_timeline(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TimelineQuery>, QueryRejection>,
) -> Result<Json<TimelineResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("contact"))?;
    timeline(state, actor, ActivityTarget::Contact(id), query).await
}

#[utoipa::path(
    get,
    path = "/deals/{id}/timeline",
    tag = "activity",
    operation_id = "listDealTimeline",
    params(("id" = Uuid, Path), TimelineQuery),
    responses(
        (status = 200, description = "Comments, records and history of the deal, newest first", body = TimelineResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Deal not found in this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_deal_timeline(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TimelineQuery>, QueryRejection>,
) -> Result<Json<TimelineResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("deal"))?;
    timeline(state, actor, ActivityTarget::Deal(id), query).await
}

#[utoipa::path(
    post,
    path = "/activities",
    tag = "activity",
    operation_id = "registerActivity",
    request_body = RegisterActivityBody,
    responses(
        (status = 201, description = "Registered, now or by an earlier request with the same action_id, with the caller as author", body = ActivityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The record of this action_id was removed, came from somebody else, or is about a contact or deal the person no longer sees", body = ErrorBody),
        (status = 409, description = "refused: everybody in the deal was anonymized", body = ErrorBody),
        (status = 422, description = "Invalid contact_id, deal_id, kind, occurred_at, text or amount_cents", body = ErrorBody),
    )
)]
async fn register_activity(
    State(state): State<ActivityState>,
    actor: Actor,
    body: Result<Json<RegisterActivityBody>, JsonRejection>,
) -> Result<(StatusCode, Json<ActivityResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state.register.handle(&actor, body.try_into()?).await?;
    Ok((StatusCode::CREATED, Json(response.data.try_into()?)))
}

#[utoipa::path(
    put,
    path = "/activities/{id}",
    tag = "activity",
    operation_id = "updateActivity",
    params(("id" = Uuid, Path)),
    request_body = UpdateActivityBody,
    responses(
        (status = 200, description = "Saved; the author and the contact or deal stay", body = ActivityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or neither the author, the owner nor an admin", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or an entry written by the system", body = ErrorBody),
        (status = 409, description = "conflict: changed by someone else, or erased, meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid kind, occurred_at, text or amount_cents", body = ErrorBody),
    )
)]
async fn update_activity(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateActivityBody>, JsonRejection>,
) -> Result<Json<ActivityResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("activity"))?;
    let Json(body) = body?;
    let request = UpdateActivityRequest {
        id,
        version: body.version,
        kind: body.kind.into(),
        occurred_at: body.occurred_at,
        text: body.text,
        amount_cents: body.amount_cents,
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.try_into()?))
}

#[utoipa::path(
    delete,
    path = "/activities/{id}",
    tag = "activity",
    operation_id = "removeActivity",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed", body = ActivityResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or neither the author, the owner nor an admin", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or an entry written by the system", body = ErrorBody),
    )
)]
async fn remove_activity(
    State(state): State<ActivityState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ActivityResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("activity"))?;
    let response = state
        .remove
        .handle(&actor, RemoveActivityRequest { id })
        .await?;
    Ok(Json(response.data.try_into()?))
}
