mod dto;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{DefaultBodyLimit, FromRequest, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;

use self::dto::{ChangePhotoLogoQuery, PhotoLogoResponse};
use crate::application::usecases::photo_logo::PhotoLogoDesk;
use crate::application::usecases::photo_logo::remove::{
    RemovePhotoLogoRequest, RemovePhotoLogoUseCase,
};
use crate::application::usecases::photo_logo::save::{
    MAX_LOGO_BYTES, SavePhotoLogoRequest, SavePhotoLogoUseCase, too_heavy,
};
use crate::application::usecases::photo_logo::show::ShowPhotoLogoUseCase;
use crate::application::usecases::property::MANAGE_SITE;

#[derive(OpenApi)]
#[openapi(paths(show_photo_logo, save_photo_logo, remove_photo_logo))]
pub struct ApiDoc;

#[derive(Clone)]
struct PhotoLogoState {
    show: Arc<ShowPhotoLogoUseCase>,
    save: Arc<SavePhotoLogoUseCase>,
    remove: Arc<RemovePhotoLogoUseCase>,
}

pub fn router(desk: PhotoLogoDesk) -> Router {
    let state = PhotoLogoState {
        show: Arc::new(ShowPhotoLogoUseCase::new(desk.clone())),
        save: Arc::new(SavePhotoLogoUseCase::new(desk.clone())),
        remove: Arc::new(RemovePhotoLogoUseCase::new(desk)),
    };
    Router::new()
        .route(
            "/photo-logo",
            get(show_photo_logo)
                .put(save_photo_logo)
                .delete(remove_photo_logo)
                .layer(DefaultBodyLimit::max(MAX_LOGO_BYTES)),
        )
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/photo-logo",
    tag = "property photo",
    operation_id = "showPhotoLogo",
    responses(
        (status = 200, description = "The logo that the photos of the account carry, and how many still wait for it", body = PhotoLogoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn show_photo_logo(
    State(state): State<PhotoLogoState>,
    actor: Actor,
) -> Result<Json<PhotoLogoResponse>, UseCaseError> {
    Ok(Json(state.show.handle(&actor).await?.data.into()))
}

#[utoipa::path(
    put,
    path = "/photo-logo",
    tag = "property photo",
    operation_id = "savePhotoLogo",
    params(ChangePhotoLogoQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a JPG, PNG or WebP up to 5 MB"),
    responses(
        (status = 200, description = "Saved. The photos of the account get it one at a time", body = PhotoLogoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without workspace:write or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the logo changed meanwhile. server_full, with the message to show: the disk is almost full. In an agency also refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Field logo: wrong type, too large or unreadable. Or without version", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn save_photo_logo(
    State(state): State<PhotoLogoState>,
    actor: Actor,
    query: Result<Query<ChangePhotoLogoQuery>, QueryRejection>,
    request: Request,
) -> Result<Json<PhotoLogoResponse>, UseCaseError> {
    // Before the whole file is read.
    actor.require(MANAGE_SITE)?;
    let Query(ChangePhotoLogoQuery { version }) = query?;
    let bytes = Bytes::from_request(request, &())
        .await
        .map_err(|rejection| match rejection.status() {
            StatusCode::PAYLOAD_TOO_LARGE => too_heavy(),
            _ => UseCaseError::validation("logo", "O envio falhou. Tente de novo."),
        })?;
    let request = SavePhotoLogoRequest {
        version,
        bytes: bytes.into(),
    };
    Ok(Json(state.save.handle(&actor, request).await?.data.into()))
}

#[utoipa::path(
    delete,
    path = "/photo-logo",
    tag = "property photo",
    operation_id = "removePhotoLogo",
    params(ChangePhotoLogoQuery),
    responses(
        (status = 200, description = "Without a logo. The photos of the account lose it one at a time", body = PhotoLogoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without workspace:write or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the logo changed meanwhile. In an agency also refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_photo_logo(
    State(state): State<PhotoLogoState>,
    actor: Actor,
    query: Result<Query<ChangePhotoLogoQuery>, QueryRejection>,
) -> Result<Json<PhotoLogoResponse>, UseCaseError> {
    actor.require(MANAGE_SITE)?;
    let Query(ChangePhotoLogoQuery { version }) = query?;
    let request = RemovePhotoLogoRequest { version };
    let response = state.remove.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}
