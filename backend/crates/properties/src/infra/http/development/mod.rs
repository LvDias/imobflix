// shortcut: only the contract, the rules come next and take this out
#[allow(dead_code)]
pub mod dto;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    DeveloperListResponse, DeveloperResponse, DevelopmentErrorBody, DevelopmentHistoryListResponse,
    DevelopmentListResponse, DevelopmentResponse, DevelopmentVersionQuery, ListDevelopersQuery,
    ListDevelopmentsQuery, PriceListNoticeListResponse, RegisterDevelopmentBody,
    RemovedDevelopmentListResponse, RenameDeveloperBody, UpdateDevelopmentBody,
};
use super::property::dto::{PropertyPageQuery, PropertyPlacesResponse};
use super::property::page;
use crate::application::usecases::property::{READ, WRITE};

#[derive(OpenApi)]
#[openapi(paths(
    list_developments,
    register_development,
    list_development_places,
    list_removed_developments,
    list_price_list_notices,
    get_development,
    update_development,
    remove_development,
    restore_development,
    list_development_history,
    list_developers,
    rename_developer
))]
pub struct ApiDoc;

pub fn router() -> Router {
    Router::new()
        .route(
            "/developments",
            get(list_developments).post(register_development),
        )
        .route("/developments/places", get(list_development_places))
        .route("/developments/removed", get(list_removed_developments))
        .route(
            "/developments/price-list-notices",
            get(list_price_list_notices),
        )
        .route(
            "/developments/{id}",
            get(get_development)
                .patch(update_development)
                .delete(remove_development),
        )
        .route("/developments/{id}/restoration", post(restore_development))
        .route("/developments/{id}/history", get(list_development_history))
        .route("/developers", get(list_developers))
        .route("/developers/{id}", put(rename_developer))
}

pub fn found<T>(ids: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("development"))
}

/// Until the rules exist, nobody has a development.
pub fn not_yet<T>() -> Result<T, UseCaseError> {
    Err(UseCaseError::NotFound("development"))
}

#[utoipa::path(
    get,
    path = "/developments",
    tag = "development",
    operation_id = "listDevelopments",
    params(ListDevelopmentsQuery),
    responses(
        (status = 200, description = "By the last change unless sort says otherwise; without price or delivery, last. bedrooms_from, price_from and price_to have to match in the same floor plan, never an unavailable one. City needs state and district needs city", body = DevelopmentListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_developments(
    actor: Actor,
    query: Result<Query<ListDevelopmentsQuery>, QueryRejection>,
) -> Result<Json<DevelopmentListResponse>, UseCaseError> {
    actor.require(READ)?;
    let Query(query) = query?;
    PageRequest::new(query.page, query.per_page)?;
    not_yet()
}

#[utoipa::path(
    post,
    path = "/developments",
    tag = "development",
    operation_id = "registerDevelopment",
    request_body = RegisterDevelopmentBody,
    responses(
        (status = 201, description = "Registered. Its developer is the one of the account with this name, or a new one", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "same_name, never because of a removed one: ask, and send accepts_same_name to register it anyway", body = DevelopmentErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn register_development(
    actor: Actor,
    body: Result<Json<RegisterDevelopmentBody>, JsonRejection>,
) -> Result<(StatusCode, Json<DevelopmentResponse>), UseCaseError> {
    actor.require(WRITE)?;
    body?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developments/places",
    tag = "development",
    operation_id = "listDevelopmentPlaces",
    responses(
        (status = 200, description = "States, cities and districts of the developments, in alphabetical order", body = PropertyPlacesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn list_development_places(
    actor: Actor,
) -> Result<Json<PropertyPlacesResponse>, UseCaseError> {
    actor.require(READ)?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developments/removed",
    tag = "development",
    operation_id = "listRemovedDevelopments",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "The removed ones the person may restore, the latest first", body = RemovedDevelopmentListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_removed_developments(
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<RemovedDevelopmentListResponse>, UseCaseError> {
    actor.require(READ)?;
    page(query)?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developments/price-list-notices",
    tag = "development",
    operation_id = "listPriceListNotices",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "The price lists that end in up to 5 days or already ended, by the last day. None with a newer list, or when every floor plan is unavailable", body = PriceListNoticeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_price_list_notices(
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PriceListNoticeListResponse>, UseCaseError> {
    actor.require(READ)?;
    page(query)?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developments/{id}",
    tag = "development",
    operation_id = "getDevelopment",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "With its floor plans, their prices and the calculated ranges", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn get_development(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DevelopmentResponse>, UseCaseError> {
    actor.require(READ)?;
    found(ids)?;
    not_yet()
}

#[utoipa::path(
    patch,
    path = "/developments/{id}",
    tag = "development",
    operation_id = "updateDevelopment",
    params(("id" = Uuid, Path)),
    request_body = UpdateDevelopmentBody,
    responses(
        (status = 200, description = "Saved. No deal changes", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. same_name, never because of a removed one: ask, and send accepts_same_name to save it anyway", body = DevelopmentErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn update_development(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateDevelopmentBody>, JsonRejection>,
) -> Result<Json<DevelopmentResponse>, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    body?;
    not_yet()
}

#[utoipa::path(
    delete,
    path = "/developments/{id}",
    tag = "development",
    operation_id = "removeDevelopment",
    params(("id" = Uuid, Path), DevelopmentVersionQuery),
    responses(
        (status = 204, description = "Removed with its floor plans, price lists and photos, which come back with it. The deals keep the text they have"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, registered by someone else, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_development(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<DevelopmentVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    query?;
    not_yet()
}

#[utoipa::path(
    post,
    path = "/developments/{id}/restoration",
    tag = "development",
    operation_id = "restoreDevelopment",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Back in the list, as it was", body = DevelopmentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, registered by someone else, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn restore_development(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DevelopmentResponse>, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developments/{id}/history",
    tag = "development",
    operation_id = "listDevelopmentHistory",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The latest first. Never a text nor a price", body = DevelopmentHistoryListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_development_history(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<DevelopmentHistoryListResponse>, UseCaseError> {
    actor.require(READ)?;
    found(ids)?;
    page(query)?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developers",
    tag = "development",
    operation_id = "listDevelopers",
    params(ListDevelopersQuery),
    responses(
        (status = 200, description = "The ones of some development that was not removed, in alphabetical order", body = DeveloperListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_developers(
    actor: Actor,
    query: Result<Query<ListDevelopersQuery>, QueryRejection>,
) -> Result<Json<DeveloperListResponse>, UseCaseError> {
    actor.require(READ)?;
    let Query(query) = query?;
    PageRequest::new(query.page, query.per_page)?;
    not_yet()
}

#[utoipa::path(
    put,
    path = "/developers/{id}",
    tag = "development",
    operation_id = "renameDeveloper",
    params(("id" = Uuid, Path)),
    request_body = RenameDeveloperBody,
    responses(
        (status = 200, description = "Renamed in every development of it, the removed ones too, which developments_count leaves out. The deals keep the text they have", body = DeveloperResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: another developer has this name, and nothing is joined", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn rename_developer(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RenameDeveloperBody>, JsonRejection>,
) -> Result<Json<DeveloperResponse>, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    body?;
    not_yet()
}
