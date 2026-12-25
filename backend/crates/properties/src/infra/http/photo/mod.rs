pub mod dto;
#[cfg(test)]
pub(super) mod tests;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    OrderPropertyPhotosBody, PropertyPhotoListResponse, PropertyPhotoResponse,
    SendPropertyPhotoQuery, UpdatePropertyPhotoBody,
};
use super::property::property_id;
use crate::application::usecases::photo::PhotoDesk;
use crate::application::usecases::photo::list::{ListPhotosRequest, ListPhotosUseCase};
use crate::application::usecases::photo::prepare_again::{
    PreparePhotoAgainRequest, PreparePhotoAgainUseCase,
};
use crate::application::usecases::photo::remove::{RemovePhotoRequest, RemovePhotoUseCase};
use crate::application::usecases::photo::reorder::{ReorderPhotosRequest, ReorderPhotosUseCase};
use crate::application::usecases::photo::send::{SendPhotoRequest, SendPhotoUseCase};
use crate::application::usecases::photo::set_caption::{
    SetPhotoCaptionRequest, SetPhotoCaptionUseCase,
};
use crate::application::usecases::property::WRITE;
use crate::enterprise::value_objects::{MAX_PHOTO_BYTES, PhotoFile, PhotoKind, PhotoOwner};

#[derive(OpenApi)]
#[openapi(paths(
    list_property_photos,
    send_property_photo,
    order_property_photos,
    update_property_photo,
    remove_property_photo,
    prepare_property_photo_again
))]
pub struct ApiDoc;

/// The same answers for the photos of a property, of a development and of a floor plan.
#[derive(Clone)]
pub struct PhotoState {
    list: Arc<ListPhotosUseCase>,
    send: Arc<SendPhotoUseCase>,
    reorder: Arc<ReorderPhotosUseCase>,
    set_caption: Arc<SetPhotoCaptionUseCase>,
    remove: Arc<RemovePhotoUseCase>,
    prepare_again: Arc<PreparePhotoAgainUseCase>,
}

impl PhotoState {
    pub fn new(desk: PhotoDesk) -> Self {
        Self {
            list: Arc::new(ListPhotosUseCase::new(desk.clone())),
            send: Arc::new(SendPhotoUseCase::new(desk.clone())),
            reorder: Arc::new(ReorderPhotosUseCase::new(desk.clone())),
            set_caption: Arc::new(SetPhotoCaptionUseCase::new(desk.clone())),
            remove: Arc::new(RemovePhotoUseCase::new(desk.clone())),
            prepare_again: Arc::new(PreparePhotoAgainUseCase::new(desk)),
        }
    }

    pub async fn list(
        &self,
        actor: &Actor,
        owner: PhotoOwner,
    ) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
        let response = self.list.handle(actor, ListPhotosRequest { owner }).await?;
        Ok(Json(response.data.into()))
    }

    /// After the permission, because it reads the whole file.
    pub async fn send(
        &self,
        actor: &Actor,
        owner: PhotoOwner,
        query: SendPropertyPhotoQuery,
        request: Request,
    ) -> Result<(StatusCode, Json<PropertyPhotoResponse>), UseCaseError> {
        let bytes = Bytes::from_request(request, &())
            .await
            .map_err(|rejection| unreadable_file(&rejection, owner.kind()))?;
        let request = SendPhotoRequest {
            owner,
            action_id: query.action_id,
            batch_id: query.batch_id,
            batch_place: query.place,
            bytes: bytes.into(),
        };
        let data = self.send.handle(actor, request).await?.data.into();
        Ok((StatusCode::CREATED, Json(PropertyPhotoResponse { data })))
    }

    pub async fn order(
        &self,
        actor: &Actor,
        owner: PhotoOwner,
        body: OrderPropertyPhotosBody,
    ) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
        let request = ReorderPhotosRequest {
            owner,
            version: body.version,
            photo_ids: body.photo_ids,
        };
        let response = self.reorder.handle(actor, request).await?;
        Ok(Json(response.data.into()))
    }

    pub async fn update(
        &self,
        actor: &Actor,
        (owner, id): (PhotoOwner, Uuid),
        body: UpdatePropertyPhotoBody,
    ) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
        let caption = body.caption;
        let request = SetPhotoCaptionRequest { owner, id, caption };
        let data = self.set_caption.handle(actor, request).await?.data.into();
        Ok(Json(PropertyPhotoResponse { data }))
    }

    pub async fn remove(
        &self,
        actor: &Actor,
        (owner, id): (PhotoOwner, Uuid),
    ) -> Result<StatusCode, UseCaseError> {
        let request = RemovePhotoRequest { owner, id };
        self.remove.handle(actor, request).await?;
        Ok(StatusCode::NO_CONTENT)
    }

    pub async fn prepare_again(
        &self,
        actor: &Actor,
        (owner, id): (PhotoOwner, Uuid),
    ) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
        let request = PreparePhotoAgainRequest { owner, id };
        let data = self.prepare_again.handle(actor, request).await?.data;
        let data = data.into();
        Ok(Json(PropertyPhotoResponse { data }))
    }
}

pub fn router(desk: PhotoDesk) -> Router {
    Router::new()
        .route(
            "/properties/{id}/photos",
            get(list_property_photos)
                .post(send_property_photo)
                .layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES)),
        )
        .route("/properties/{id}/photos/order", put(order_property_photos))
        .route(
            "/properties/{id}/photos/{photo_id}",
            patch(update_property_photo).delete(remove_property_photo),
        )
        .route(
            "/properties/{id}/photos/{photo_id}/preparation",
            post(prepare_property_photo_again),
        )
        .with_state(PhotoState::new(desk))
}

fn photo_ids(
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<(PhotoOwner, Uuid), UseCaseError> {
    ids.map(|Path((property_id, id))| (PhotoOwner::Property(property_id), id))
        .map_err(|_| UseCaseError::NotFound("photo"))
}

fn unreadable_file(rejection: &BytesRejection, kind: PhotoKind) -> UseCaseError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        PhotoFile::too_large(kind)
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
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn list_property_photos(
    State(state): State<PhotoState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
    let owner = PhotoOwner::Property(property_id(id)?);
    state.list(&actor, owner).await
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
        (status = 403, description = "No permission or no workspace yet, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "refused: the same photo is already in this property, or the property was removed. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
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
    let owner = PhotoOwner::Property(property_id(id)?);
    let Query(query) = query?;
    state.send(&actor, owner, query, request).await
}

#[utoipa::path(
    put,
    path = "/properties/{id}/photos/order",
    tag = "property photo",
    operation_id = "orderPropertyPhotos",
    params(("id" = Uuid, Path)),
    request_body = OrderPropertyPhotosBody,
    responses(
        (status = 200, description = "The photos in the new order. The first one that is ready is the cover", body = PropertyPhotoListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "A photo came in, left or moved meanwhile. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "photo_ids does not have every photo once", body = ErrorBody),
    )
)]
async fn order_property_photos(
    State(state): State<PhotoState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<OrderPropertyPhotosBody>, JsonRejection>,
) -> Result<Json<PropertyPhotoListResponse>, UseCaseError> {
    let owner = PhotoOwner::Property(property_id(id)?);
    let Json(body) = body?;
    state.order(&actor, owner, body).await
}

#[utoipa::path(
    patch,
    path = "/properties/{id}/photos/{photo_id}",
    tag = "property photo",
    operation_id = "updatePropertyPhoto",
    params(("id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    request_body = UpdatePropertyPhotoBody,
    responses(
        (status = 200, description = "Saved", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: in an agency, the captor changed meanwhile. refused, with the message to show: the property was removed or lost the data of its owner, or what the person may do in the agency changed meanwhile", body = ErrorBody),
        (status = 422, description = "Field caption: longer than 120 characters", body = ErrorBody),
    )
)]
async fn update_property_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdatePropertyPhotoBody>, JsonRejection>,
) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
    let ids = photo_ids(ids)?;
    let Json(body) = body?;
    state.update(&actor, ids, body).await
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/photos/{photo_id}",
    tag = "property photo",
    operation_id = "removePropertyPhoto",
    params(("id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Erased with all its versions. There is no restore"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: in an agency, the captor changed meanwhile. refused, with the message to show: the property was removed or lost the data of its owner, or what the person may do in the agency changed meanwhile", body = ErrorBody),
    )
)]
async fn remove_property_photo(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    state.remove(&actor, photo_ids(ids)?).await
}

#[utoipa::path(
    post,
    path = "/properties/{id}/photos/{photo_id}/preparation",
    tag = "property photo",
    operation_id = "preparePropertyPhotoAgain",
    params(("id" = Uuid, Path), ("photo_id" = Uuid, Path)),
    responses(
        (status = 200, description = "A photo that failed waits to be prepared again. Any other stays as it is", body = PropertyPhotoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: in an agency, the captor changed meanwhile. refused, with the message to show: the property was removed or lost the data of its owner, or what the person may do in the agency changed meanwhile", body = ErrorBody),
    )
)]
async fn prepare_property_photo_again(
    State(state): State<PhotoState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyPhotoResponse>, UseCaseError> {
    state.prepare_again(&actor, photo_ids(ids)?).await
}
