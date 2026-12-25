use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use super::development::found;
use super::photo::PhotoState;
use super::photo::dto::{
    OrderPropertyPhotosBody, PropertyPhotoListResponse, PropertyPhotoResponse,
    SendPropertyPhotoQuery, UpdatePropertyPhotoBody,
};
use crate::application::usecases::photo::PhotoDesk;
use crate::application::usecases::property::{READ, WRITE};
use crate::enterprise::value_objects::{MAX_PHOTO_BYTES, PhotoOwner};

#[derive(OpenApi)]
#[openapi(paths(
    list_development_photos,
    send_development_photo,
    order_development_photos,
    update_development_photo,
    remove_development_photo,
    prepare_development_photo_again,
    list_floor_plan_photos,
    send_floor_plan_photo,
    order_floor_plan_photos,
    update_floor_plan_photo,
    remove_floor_plan_photo,
    prepare_floor_plan_photo_again
))]
pub struct ApiDoc;

pub fn router(desk: PhotoDesk) -> Router {
    Router::new()
        .route(
            "/developments/{id}/photos",
            get(list_development_photos)
                .post(send_development_photo)
                .layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES)),
        )
        .route(
            "/developments/{id}/photos/order",
            put(order_development_photos),
        )
        .route(
            "/developments/{id}/photos/{photo_id}",
            patch(update_development_photo).delete(remove_development_photo),
        )
        .route(
            "/developments/{id}/photos/{photo_id}/preparation",
            post(prepare_development_photo_again),
        )
        .route(
            "/developments/{id}/floor-plans/{floor_plan_id}/photos",
            get(list_floor_plan_photos)
                .post(send_floor_plan_photo)
                .layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES)),
        )
        .route(
            "/developments/{id}/floor-plans/{floor_plan_id}/photos/order",
            put(order_floor_plan_photos),
        )
        .route(
            "/developments/{id}/floor-plans/{floor_plan_id}/photos/{photo_id}",
            patch(update_floor_plan_photo).delete(remove_floor_plan_photo),
        )
        .route(
            "/developments/{id}/floor-plans/{floor_plan_id}/photos/{photo_id}/preparation",
            post(prepare_floor_plan_photo_again),
        )
        .with_state(PhotoState::new(desk))
}

fn floor_plan((development_id, id): (Uuid, Uuid)) -> PhotoOwner {
    PhotoOwner::FloorPlan { development_id, id }
}

#[utoipa::path(
    get,
    path = "/developments/{id}/photos",
    tag = "development photo",
    operation_id = "listDevelopmentPhotos",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every photo in the order of the development; not paginated, because it has at most 40. The cover is the first one that is ready", body = PropertyPhotoListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn list_development_photos(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
    actor.require(READ)?;
    let owner = PhotoOwner::Development(found(ids)?);
    state.list(&actor, owner).await
}

#[utoipa::path(
    post,
    path = "/developments/{id}/photos",
    tag = "development photo",
    operation_id = "sendDevelopmentPhoto",
    params(("id" = Uuid, Path), SendPropertyPhotoQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 201, description = "Saved and waiting to be prepared: the list says when it is ready", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused: the same photo is already in this development, or it was removed. photo_space_full: the account has no more space, properties and developments together. photo_server_full: the server has none", body = ErrorBody),
        (status = 422, description = "Field file: wrong type, too large or already 40 photos. Field place: out of range", body = ErrorBody),
        (status = 429, description = "Too many photos in this hour or at the same time, properties and developments together, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn send_development_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<SendPropertyPhotoQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<PropertyPhotoResponse>), UseCaseError> {
    actor.require(WRITE)?;
    let owner = PhotoOwner::Development(found(ids)?);
    let Query(query) = query?;
    state.send(&actor, owner, query, request).await
}

#[utoipa::path(
    put,
    path = "/developments/{id}/photos/order",
    tag = "development photo",
    operation_id = "orderDevelopmentPhotos",
    params(("id" = Uuid, Path)),
    request_body = OrderPropertyPhotosBody,
    responses(
        (status = 200, description = "The photos in the new order. The first one that is ready is the cover", body = PropertyPhotoListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "A photo came in, left or moved meanwhile", body = ErrorBody),
        (status = 422, description = "photo_ids does not have every photo once", body = ErrorBody),
    )
)]
async fn order_development_photos(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<OrderPropertyPhotosBody>, JsonRejection>,
) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let owner = PhotoOwner::Development(found(ids)?);
    let Json(body) = body?;
    state.order(&actor, owner, body).await
}

#[utoipa::path(
    patch,
    path = "/developments/{id}/photos/{photo_id}",
    tag = "development photo",
    operation_id = "updateDevelopmentPhoto",
    params(("id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    request_body = UpdatePropertyPhotoBody,
    responses(
        (status = 200, description = "Saved", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Field caption: longer than 120 characters", body = ErrorBody),
    )
)]
async fn update_development_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdatePropertyPhotoBody>, JsonRejection>,
) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let (id, photo_id) = found(ids)?;
    let Json(body) = body?;
    let ids = (PhotoOwner::Development(id), photo_id);
    state.update(&actor, ids, body).await
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/photos/{photo_id}",
    tag = "development photo",
    operation_id = "removeDevelopmentPhoto",
    params(("id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Erased with all its versions. There is no restore"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn remove_development_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    actor.require(WRITE)?;
    let (id, photo_id) = found(ids)?;
    state
        .remove(&actor, (PhotoOwner::Development(id), photo_id))
        .await
}

#[utoipa::path(
    post,
    path = "/developments/{id}/photos/{photo_id}/preparation",
    tag = "development photo",
    operation_id = "prepareDevelopmentPhotoAgain",
    params(("id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    responses(
        (status = 200, description = "A photo that failed waits to be prepared again. Any other stays as it is", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn prepare_development_photo_again(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let (id, photo_id) = found(ids)?;
    let ids = (PhotoOwner::Development(id), photo_id);
    state.prepare_again(&actor, ids).await
}

#[utoipa::path(
    get,
    path = "/developments/{id}/floor-plans/{floor_plan_id}/photos",
    tag = "floor plan photo",
    operation_id = "listFloorPlanPhotos",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every photo in the order of the floor plan; not paginated, because it has at most 5. The cover is the first one that is ready", body = PropertyPhotoListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn list_floor_plan_photos(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
    actor.require(READ)?;
    state.list(&actor, floor_plan(found(ids)?)).await
}

#[utoipa::path(
    post,
    path = "/developments/{id}/floor-plans/{floor_plan_id}/photos",
    tag = "floor plan photo",
    operation_id = "sendFloorPlanPhoto",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path), SendPropertyPhotoQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 201, description = "Saved and waiting to be prepared: the list says when it is ready", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused: the same photo is already in this floor plan, or it was removed. photo_space_full: the account has no more space, properties and developments together. photo_server_full: the server has none", body = ErrorBody),
        (status = 422, description = "Field file: wrong type, too large or already 5 photos. Field place: out of range", body = ErrorBody),
        (status = 429, description = "Too many photos in this hour or at the same time, properties and developments together, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn send_floor_plan_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<SendPropertyPhotoQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<PropertyPhotoResponse>), UseCaseError> {
    actor.require(WRITE)?;
    let owner = floor_plan(found(ids)?);
    let Query(query) = query?;
    state.send(&actor, owner, query, request).await
}

#[utoipa::path(
    put,
    path = "/developments/{id}/floor-plans/{floor_plan_id}/photos/order",
    tag = "floor plan photo",
    operation_id = "orderFloorPlanPhotos",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path)),
    request_body = OrderPropertyPhotosBody,
    responses(
        (status = 200, description = "The photos in the new order. The first one that is ready is the cover", body = PropertyPhotoListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "A photo came in, left or moved meanwhile", body = ErrorBody),
        (status = 422, description = "photo_ids does not have every photo once", body = ErrorBody),
    )
)]
async fn order_floor_plan_photos(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<OrderPropertyPhotosBody>, JsonRejection>,
) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let owner = floor_plan(found(ids)?);
    let Json(body) = body?;
    state.order(&actor, owner, body).await
}

#[utoipa::path(
    patch,
    path = "/developments/{id}/floor-plans/{floor_plan_id}/photos/{photo_id}",
    tag = "floor plan photo",
    operation_id = "updateFloorPlanPhoto",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    request_body = UpdatePropertyPhotoBody,
    responses(
        (status = 200, description = "Saved", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Field caption: longer than 120 characters", body = ErrorBody),
    )
)]
async fn update_floor_plan_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdatePropertyPhotoBody>, JsonRejection>,
) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let (id, floor_plan_id, photo_id) = found(ids)?;
    let ids = (floor_plan((id, floor_plan_id)), photo_id);
    let Json(body) = body?;
    state.update(&actor, ids, body).await
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/floor-plans/{floor_plan_id}/photos/{photo_id}",
    tag = "floor plan photo",
    operation_id = "removeFloorPlanPhoto",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Erased with all its versions. There is no restore"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn remove_floor_plan_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    actor.require(WRITE)?;
    let (id, floor_plan_id, photo_id) = found(ids)?;
    let ids = (floor_plan((id, floor_plan_id)), photo_id);
    state.remove(&actor, ids).await
}

#[utoipa::path(
    post,
    path = "/developments/{id}/floor-plans/{floor_plan_id}/photos/{photo_id}/preparation",
    tag = "floor plan photo",
    operation_id = "prepareFloorPlanPhotoAgain",
    params(("id" = Uuid, Path), ("floor_plan_id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    responses(
        (status = 200, description = "A photo that failed waits to be prepared again. Any other stays as it is", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn prepare_floor_plan_photo_again(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let (id, floor_plan_id, photo_id) = found(ids)?;
    let ids = (floor_plan((id, floor_plan_id)), photo_id);
    state.prepare_again(&actor, ids).await
}
