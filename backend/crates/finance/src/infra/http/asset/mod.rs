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
    AssetListResponse, AssetResponse, NetWorthResponse, RegisterAssetBody, UpdateAssetBody,
};
use super::position::{PositionState, RemovePositionQuery, desk, found};
use crate::application::usecases::asset::get_net_worth::{GetNetWorthRequest, GetNetWorthUseCase};
use crate::application::usecases::asset::list::{ListAssetsRequest, ListAssetsUseCase};
use crate::context::FinanceContext;
use crate::enterprise::entities::AssetData;
use crate::infra::database::PostgresNetWorthRepository;

#[derive(OpenApi)]
#[openapi(paths(list_assets, register_asset, update_asset, remove_asset, get_net_worth))]
pub struct ApiDoc;

#[derive(Clone)]
struct AssetState {
    list: Arc<ListAssetsUseCase>,
    net_worth: Arc<GetNetWorthUseCase>,
    records: PositionState<AssetData>,
}

pub fn router(context: &FinanceContext) -> Router {
    let net_worth_repository = Arc::new(PostgresNetWorthRepository::new(context.pool.clone()));
    let state = AssetState {
        list: Arc::new(ListAssetsUseCase::new(desk(context))),
        net_worth: Arc::new(GetNetWorthUseCase::new(
            context.book_access(),
            net_worth_repository,
        )),
        records: PositionState::new(context),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/assets",
            get(list_assets).post(register_asset),
        )
        .route(
            "/finance/books/{book_id}/assets/{id}",
            put(update_asset).delete(remove_asset),
        )
        .route("/finance/books/{book_id}/net-worth", get(get_net_worth))
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/assets",
    tag = "finance_asset",
    operation_id = "listFinanceAssets",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The highest value first, never paginated (500 at most). total is in cents", body = AssetListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
    )
)]
async fn list_assets(
    State(state): State<AssetState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<AssetListResponse>, UseCaseError> {
    let request = ListAssetsRequest {
        book_id: found(path)?,
    };
    Ok(Json(state.list.handle(&actor, request).await?.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/assets",
    tag = "finance_asset",
    operation_id = "registerFinanceAsset",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterAssetBody,
    responses(
        (status = 201, description = "Registered; the same action_id again answers the first one", body = AssetResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
        (status = 409, description = "The book was removed meanwhile, or it already has 500 (refused)", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn register_asset(
    State(state): State<AssetState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterAssetBody>, JsonRejection>,
) -> Result<(StatusCode, Json<AssetResponse>), UseCaseError> {
    let book_id = found(path)?;
    let Json(body) = body?;
    let action_id = body.action_id;
    let records = &state.records;
    let saved = records
        .register(&actor, book_id, action_id, body.data()?)
        .await?;
    Ok((StatusCode::CREATED, Json((&saved.record).into())))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/assets/{id}",
    tag = "finance_asset",
    operation_id = "updateFinanceAsset",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateAssetBody,
    responses(
        (status = 200, description = "Saved; external_reference stays as it was", body = AssetResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version", body = ErrorBody),
        (status = 422, description = "Invalid field, or one left out", body = ErrorBody),
    )
)]
async fn update_asset(
    State(state): State<AssetState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateAssetBody>, JsonRejection>,
) -> Result<Json<AssetResponse>, UseCaseError> {
    let ids = found(path)?;
    let Json(body) = body?;
    let version = body.version;
    let records = &state.records;
    let saved = records.update(&actor, ids, version, body.data()?).await?;
    Ok(Json((&saved.record).into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/assets/{id}",
    tag = "finance_asset",
    operation_id = "removeFinanceAsset",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path), RemovePositionQuery),
    responses(
        (status = 200, description = "Removed; no entry changes", body = AssetResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such record in a book of this person", body = ErrorBody),
        (status = 409, description = "Stale version", body = ErrorBody),
        (status = 422, description = "No version", body = ErrorBody),
    )
)]
async fn remove_asset(
    State(state): State<AssetState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<RemovePositionQuery>, QueryRejection>,
) -> Result<Json<AssetResponse>, UseCaseError> {
    let ids = found(path)?;
    let Query(query) = query?;
    let removed = state.records.remove(&actor, ids, query.version).await?;
    Ok(Json((&removed.record).into()))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/net-worth",
    tag = "finance_asset",
    operation_id = "getFinanceNetWorth",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Assets plus accumulated investments minus loans and card debts, today. investments is what was invested minus what was redeemed, settled and dated up to today, never below zero in each risk. Open invoices are not in it", body = NetWorthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "No such book for this person", body = ErrorBody),
    )
)]
async fn get_net_worth(
    State(state): State<AssetState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<NetWorthResponse>, UseCaseError> {
    let request = GetNetWorthRequest {
        book_id: found(path)?,
        today: clock::business_date(clock::now()),
    };
    let response = state.net_worth.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}
