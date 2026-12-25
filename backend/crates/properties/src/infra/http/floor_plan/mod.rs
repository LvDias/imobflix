// shortcut: only the contract, the rules come next and take this out
#[allow(dead_code)]
pub mod dto;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::routing::{post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AddFloorPlanBody, FloorPlanResponse, SetFloorPlanAvailabilityBody, UpdateFloorPlanBody,
};
use super::development::dto::DevelopmentVersionQuery;
use super::development::{found, not_yet};
use crate::application::usecases::property::WRITE;

#[derive(OpenApi)]
#[openapi(paths(
    add_floor_plan,
    update_floor_plan,
    remove_floor_plan,
    set_floor_plan_availability
))]
pub struct ApiDoc;

pub fn router() -> Router {
    Router::new()
        .route("/developments/{id}/floor-plans", post(add_floor_plan))
        .route(
            "/developments/{id}/floor-plans/{floor_plan_id}",
            put(update_floor_plan).delete(remove_floor_plan),
        )
        .route(
            "/developments/{id}/floor-plans/{floor_plan_id}/availability",
            put(set_floor_plan_availability),
        )
}

#[utoipa::path(
    post,
    path = "/developments/{id}/floor-plans",
    tag = "floor plan",
    operation_id = "addFloorPlan",
    params(("id" = Uuid, Path)),
    request_body = AddFloorPlanBody,
    responses(
        (status = 201, description = "Added, without a price", body = FloorPlanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: the development has 100 floor plans, or was removed", body = ErrorBody),
        (status = 422, description = "The name of the field: missing, out of range, not of this category, or a name that another floor plan of the development has", body = ErrorBody),
    )
)]
async fn add_floor_plan(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AddFloorPlanBody>, JsonRejection>,
) -> Result<(StatusCode, Json<FloorPlanResponse>), UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    body?;
    not_yet()
}

#[utoipa::path(
    put,
    path = "/developments/{id}/floor-plans/{floor_plan_id}",
    tag = "floor plan",
    operation_id = "updateFloorPlan",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path)),
    request_body = UpdateFloorPlanBody,
    responses(
        (status = 200, description = "Saved. A new availability renews the day of the last check. No deal changes", body = FloorPlanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first", body = ErrorBody),
        (status = 422, description = "The name of the field: missing, out of range, not of this category, or a name that another floor plan of the development has", body = ErrorBody),
    )
)]
async fn update_floor_plan(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateFloorPlanBody>, JsonRejection>,
) -> Result<Json<FloorPlanResponse>, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    body?;
    not_yet()
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/floor-plans/{floor_plan_id}",
    tag = "floor plan",
    operation_id = "removeFloorPlan",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path), DevelopmentVersionQuery),
    responses(
        (status = 204, description = "Removed for good, with its photos. It leaves the price list in force and the ones waiting; the earlier ones keep its name and price, and the deals the text they have. version is the one of the floor plan"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, development registered by someone else, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_floor_plan(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<DevelopmentVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    query?;
    not_yet()
}

#[utoipa::path(
    put,
    path = "/developments/{id}/floor-plans/{floor_plan_id}/availability",
    tag = "floor plan",
    operation_id = "setFloorPlanAvailability",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path)),
    request_body = SetFloorPlanAvailabilityBody,
    responses(
        (status = 200, description = "Saved and checked today", body = FloorPlanResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn set_floor_plan_availability(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<SetFloorPlanAvailabilityBody>, JsonRejection>,
) -> Result<Json<FloorPlanResponse>, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    body?;
    not_yet()
}
