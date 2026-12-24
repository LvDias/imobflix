mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{PropertyPhotoListResponse, PropertyPhotoResponse, SendPropertyPhotoQuery};
use super::property::property_id;
use crate::application::usecases::photo::PhotoDesk;
use crate::application::usecases::photo::list::{ListPhotosRequest, ListPhotosUseCase};
use crate::application::usecases::photo::send::{SendPhotoRequest, SendPhotoUseCase};
use crate::application::usecases::property::{PropertyDesk, WRITE};
use crate::context::PropertiesContext;
use crate::enterprise::value_objects::{MAX_PHOTO_BYTES, PhotoFile};
use crate::infra::database::PostgresPhotoRepository;

#[derive(OpenApi)]
#[openapi(paths(list_property_photos, send_property_photo))]
pub struct ApiDoc;

#[derive(Clone)]
struct PhotoState {
    list: Arc<ListPhotosUseCase>,
    send: Arc<SendPhotoUseCase>,
}

pub fn router(context: &PropertiesContext, property_desk: PropertyDesk) -> Router {
    let desk = PhotoDesk {
        property_desk,
        photo_repository: Arc::new(PostgresPhotoRepository::new(context.pool.clone())),
        storage: context.storage.clone(),
    };
    let state = PhotoState {
        list: Arc::new(ListPhotosUseCase::new(desk.clone())),
        send: Arc::new(SendPhotoUseCase::new(desk)),
    };
    Router::new()
        .route(
            "/properties/{id}/photos",
            get(list_property_photos)
                .post(send_property_photo)
                .layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES)),
        )
        .with_state(state)
}

fn unreadable_file(rejection: BytesRejection) -> UseCaseError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        PhotoFile::too_large()
    } else {
        UseCaseError::validation("file", "O envio falhou. Tente de novo.")
    }
}

#[utoipa::path(
    get,
    path = "/properties/{id}/photos",
    tag = "property photo",
    operation_id = "listPropertyPhotos",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every photo in the order of the property; not paginated, because it has at most 40. The cover is the first one that is ready", body = PropertyPhotoListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn list_property_photos(
    State(state): State<PhotoState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
    let request = ListPhotosRequest {
        property_id: property_id(id)?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/photos",
    tag = "property photo",
    operation_id = "sendPropertyPhoto",
    params(("id" = Uuid, Path), SendPropertyPhotoQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 201, description = "Saved and waiting to be prepared: the list says when it is ready", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused: the same photo is already in this property, or the property was removed", body = ErrorBody),
        (status = 422, description = "Field file: wrong type, too large or already 40 photos. Field place: out of range", body = ErrorBody),
        (status = 429, description = "Too many photos in this hour or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn send_property_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<SendPropertyPhotoQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<PropertyPhotoResponse>), UseCaseError> {
    actor.require(WRITE)?;
    let property_id = property_id(id)?;
    let Query(query) = query?;
    let bytes = Bytes::from_request(request, &state)
        .await
        .map_err(unreadable_file)?;
    let request = SendPhotoRequest {
        property_id,
        action_id: query.action_id,
        batch_id: query.batch_id,
        batch_place: query.place,
        bytes: bytes.into(),
    };
    let response = state.send.handle(&actor, request).await?;
    let data = response.data.into();
    Ok((StatusCode::CREATED, Json(PropertyPhotoResponse { data })))
}
