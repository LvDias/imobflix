pub mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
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
use super::development::found;
use super::property::dto::PropertyPageQuery;
use super::property::page;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::price_list::correct::CorrectPriceListUseCase;
use crate::application::usecases::price_list::get::{GetPriceListRequest, GetPriceListUseCase};
use crate::application::usecases::price_list::list::{
    ListPriceListsRequest, ListPriceListsUseCase,
};
use crate::application::usecases::price_list::list_changes::{
    ListPriceListChangesRequest, ListPriceListChangesUseCase,
};
use crate::application::usecases::price_list::remove::{
    RemovePriceListRequest, RemovePriceListUseCase,
};
use crate::application::usecases::price_list::save::SavePriceListUseCase;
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

#[derive(Clone)]
struct PriceListState {
    list: Arc<ListPriceListsUseCase>,
    save: Arc<SavePriceListUseCase>,
    get: Arc<GetPriceListUseCase>,
    correct: Arc<CorrectPriceListUseCase>,
    remove: Arc<RemovePriceListUseCase>,
    list_changes: Arc<ListPriceListChangesUseCase>,
}

pub fn router(desk: DevelopmentDesk) -> Router {
    let state = PriceListState {
        list: Arc::new(ListPriceListsUseCase::new(desk.clone())),
        save: Arc::new(SavePriceListUseCase::new(desk.clone())),
        get: Arc::new(GetPriceListUseCase::new(desk.clone())),
        correct: Arc::new(CorrectPriceListUseCase::new(desk.clone())),
        remove: Arc::new(RemovePriceListUseCase::new(desk.clone())),
        list_changes: Arc::new(ListPriceListChangesUseCase::new(desk)),
    };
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
        .with_state(state)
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
    State(state): State<PriceListState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PriceListListResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = ListPriceListsRequest {
        development_id: found(ids)?,
        page: page(query)?,
    };
    let lists = state.list.handle(&actor, request).await?;
    Ok(Json(PriceListListResponse::new(lists.data, lists.meta)))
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
    State(state): State<PriceListState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SavePriceListBody>, JsonRejection>,
) -> Result<(StatusCode, Json<PriceListResponse>), UseCaseError> {
    actor.require(WRITE)?;
    let development_id = found(ids)?;
    let Json(body) = body?;
    let request = body.request(development_id)?;
    let saved = state.save.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(saved.data.into())))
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
    State(state): State<PriceListState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PriceListResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = GetPriceListRequest { ids: found(ids)? };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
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
        (status = 409, description = "conflict: a floor plan or a price list changed after the page was read, and nothing was saved. refused, with the message to show: the development was removed", body = ErrorBody),
        (status = 422, description = "The name of the field. starts_on also when another list starts on that day; prices when the list would be left without any price, those of removed floor plans included, or with a floor plan that is not of this development; one price as prices[0].down_payment_cents", body = ErrorBody),
    )
)]
async fn correct_price_list(
    State(state): State<PriceListState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<CorrectPriceListBody>, JsonRejection>,
) -> Result<Json<PriceListResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Json(body) = body?;
    let response = state.correct.handle(&actor, body.request(ids)?).await?;
    Ok(Json(response.data.into()))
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
        (status = 409, description = "conflict: a floor plan or a price list changed after the page was read, and nothing was saved. refused, with the message to show: it already started, also before a correction of its first day, or the development was removed", body = ErrorBody),
        (status = 422, description = "Without catalog_version", body = ErrorBody),
    )
)]
async fn remove_price_list(
    State(state): State<PriceListState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PriceListVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Query(query) = query?;
    let request = RemovePriceListRequest {
        ids,
        catalog_version: query.catalog_version,
    };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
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
    State(state): State<PriceListState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PriceListChangeListResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = ListPriceListChangesRequest {
        ids: found(ids)?,
        page: page(query)?,
    };
    let changes = state.list_changes.handle(&actor, request).await?;
    let response = PriceListChangeListResponse::new(changes.data, changes.meta);
    Ok(Json(response))
}
