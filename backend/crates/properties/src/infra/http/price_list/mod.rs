// shortcut: only the contract, the rules come next and take this out
#[allow(dead_code)]
pub mod dto;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    CorrectPriceListBody, PriceListChangeListResponse, PriceListListResponse, PriceListResponse,
    PriceListVersionQuery, SavePriceListBody,
};
use super::development::{found, not_yet};
use super::property::dto::PropertyPageQuery;
use super::property::page;
use crate::application::usecases::property::{READ, WRITE};

#[derive(OpenApi)]
#[openapi(paths(
    list_price_lists,
    save_price_list,
    get_price_list,
    correct_price_list,
    remove_price_list,
    list_price_list_changes
))]
pub struct ApiDoc;

pub fn router() -> Router {
    Router::new()
        .route(
            "/developments/{id}/price-lists",
            get(list_price_lists).post(save_price_list),
        )
        .route(
            "/developments/{id}/price-lists/{price_list_id}",
            get(get_price_list)
                .put(correct_price_list)
                .delete(remove_price_list),
        )
        .route(
            "/developments/{id}/price-lists/{price_list_id}/changes",
            get(list_price_list_changes),
        )
}

#[utoipa::path(
    get,
    path = "/developments/{id}/price-lists",
    tag = "price list",
    operation_id = "listPriceLists",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "By the first day, the latest first: the ones waiting, the one in force or expired, and the earlier ones", body = PriceListListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_price_lists(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PriceListListResponse>, UseCaseError> {
    actor.require(READ)?;
    found(ids)?;
    page(query)?;
    not_yet()
}

#[utoipa::path(
    post,
    path = "/developments/{id}/price-lists",
    tag = "price list",
    operation_id = "savePriceList",
    params(("id" = Uuid, Path)),
    request_body = SavePriceListBody,
    responses(
        (status = 201, description = "Saved. state says whether it is already in force. The previous one is kept, and no deal changes", body = PriceListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: a floor plan or a price list changed after the page was read, and nothing was saved. refused, with the message to show: the development was removed", body = ErrorBody),
        (status = 422, description = "The name of the field. starts_on also when another list starts on that day; prices without any price, or with a floor plan that is not of this development; one price as prices[0].down_payment_cents", body = ErrorBody),
    )
)]
async fn save_price_list(
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SavePriceListBody>, JsonRejection>,
) -> Result<(StatusCode, Json<PriceListResponse>), UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    let _ = body?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developments/{id}/price-lists/{price_list_id}",
    tag = "price list",
    operation_id = "getPriceList",
    params(("id" = Uuid, Path), ("price_list_id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = PriceListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn get_price_list(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PriceListResponse>, UseCaseError> {
    actor.require(READ)?;
    found(ids)?;
    not_yet()
}

#[utoipa::path(
    put,
    path = "/developments/{id}/price-lists/{price_list_id}",
    tag = "price list",
    operation_id = "correctPriceList",
    params(("id" = Uuid, Path), ("price_list_id" = Uuid, Path)),
    request_body = CorrectPriceListBody,
    responses(
        (status = 200, description = "Corrected, whichever list it is. The changes keep the old and the new values, and no deal changes", body = PriceListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: a floor plan or a price list changed after the page was read, and nothing was saved", body = ErrorBody),
        (status = 422, description = "The name of the field. starts_on also when another list starts on that day; prices without any price, or with a floor plan that is not of this development; one price as prices[0].down_payment_cents", body = ErrorBody),
    )
)]
async fn correct_price_list(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<CorrectPriceListBody>, JsonRejection>,
) -> Result<Json<PriceListResponse>, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    let _ = body?;
    not_yet()
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/price-lists/{price_list_id}",
    tag = "price list",
    operation_id = "removePriceList",
    params(("id" = Uuid, Path), ("price_list_id" = Uuid, Path), PriceListVersionQuery),
    responses(
        (status = 204, description = "Erased for good"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: a floor plan or a price list changed after the page was read, and nothing was saved. refused, with the message to show: it already started", body = ErrorBody),
        (status = 422, description = "Without catalog_version", body = ErrorBody),
    )
)]
async fn remove_price_list(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PriceListVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    actor.require(WRITE)?;
    found(ids)?;
    let _ = query?;
    not_yet()
}

#[utoipa::path(
    get,
    path = "/developments/{id}/price-lists/{price_list_id}/changes",
    tag = "price list",
    operation_id = "listPriceListChanges",
    params(("id" = Uuid, Path), ("price_list_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The latest first. Empty when it was never corrected", body = PriceListChangeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_price_list_changes(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PriceListChangeListResponse>, UseCaseError> {
    actor.require(READ)?;
    found(ids)?;
    page(query)?;
    not_yet()
}
