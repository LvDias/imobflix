mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use shared_kernel::{
    Actor, ErrorBody, FilePreview, MAX_FILE_BYTES, UseCaseError, file_name_of_headers,
};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    PropertyRentalFileListResponse, PropertyRentalFileResponse, SendPropertyRentalFileQuery,
};
use super::document::dto::PropertyFileLinkResponse;
use super::document::unreadable_file;
use super::property::desk;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::application::usecases::rental_file::RentalFileDesk;
use crate::application::usecases::rental_file::list::{
    ListRentalFilesRequest, ListRentalFilesUseCase,
};
use crate::application::usecases::rental_file::preview::{
    PreviewRentalFileRequest, PreviewRentalFileUseCase,
};
use crate::application::usecases::rental_file::remove::{
    RemoveRentalFileRequest, RemoveRentalFileUseCase,
};
use crate::application::usecases::rental_file::reveal::{
    RevealRentalFileRequest, RevealRentalFileUseCase,
};
use crate::application::usecases::rental_file::send::{
    SendRentalFileRequest, SendRentalFileUseCase,
};
use crate::context::PropertiesContext;
use crate::infra::database::{PostgresRentalFileRepository, PostgresRentalRepository};

#[derive(OpenApi)]
#[openapi(paths(
    list_property_rental_files,
    send_property_rental_file,
    remove_property_rental_file,
    reveal_property_rental_file,
    preview_property_rental_file
))]
pub struct ApiDoc;

#[derive(Clone)]
struct RentalFileState {
    list: Arc<ListRentalFilesUseCase>,
    send: Arc<SendRentalFileUseCase>,
    remove: Arc<RemoveRentalFileUseCase>,
    reveal: Arc<RevealRentalFileUseCase>,
    preview: Arc<PreviewRentalFileUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = RentalFileDesk {
        property_desk: desk(context),
        rental_repository: Arc::new(PostgresRentalRepository::new(
            context.write_door(),
            context.owner_lock.clone(),
        )),
        rental_file_repository: Arc::new(PostgresRentalFileRepository::new(context.write_door())),
        storage: context.storage.clone(),
    };
    let limit = context.reveal_limit.clone();
    let state = RentalFileState {
        list: Arc::new(ListRentalFilesUseCase::new(desk.clone())),
        send: Arc::new(SendRentalFileUseCase::new(desk.clone())),
        remove: Arc::new(RemoveRentalFileUseCase::new(desk.clone())),
        reveal: Arc::new(RevealRentalFileUseCase::new(desk.clone(), limit.clone())),
        preview: Arc::new(PreviewRentalFileUseCase::new(desk, limit)),
    };
    Router::new()
        .route(
            "/properties/{id}/rentals/{rental_id}/files",
            get(list_property_rental_files)
                .post(send_property_rental_file)
                .layer(DefaultBodyLimit::max(MAX_FILE_BYTES)),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/files/{file_id}",
            delete(remove_property_rental_file),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/files/{file_id}/reveals",
            post(reveal_property_rental_file),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/files/{file_id}/previews",
            post(preview_property_rental_file),
        )
        .with_state(state)
}

fn in_path<T>(ids: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("property rental file"))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals/{rental_id}/files",
    tag = "property rental",
    operation_id = "listPropertyRentalFiles",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every file of the rental, newest first; not paginated, because it has at most 50. Also of a rental that ended", body = PropertyRentalFileListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn list_property_rental_files(
    State(state): State<RentalFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyRentalFileListResponse>, UseCaseError> {
    let (property_id, rental_id) = in_path(ids)?;
    let request = ListRentalFilesRequest {
        property_id,
        rental_id,
    };
    let listed = state.list.handle(&actor, request).await?;
    Ok(Json(listed.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/files",
    tag = "property rental",
    operation_id = "sendPropertyRentalFile",
    params(
        ("id" = Uuid, Path),
        ("rental_id" = Uuid, Path),
        SendPropertyRentalFileQuery,
        ("X-File-Name" = String, Header, description = "Name of the file, percent-encoded (encodeURIComponent). It is a header because addresses reach logs"),
    ),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a PDF, JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 201, description = "Saved, next to the ones already there: to replace a file, send the new one and then remove the old one. Also for a rental that ended", body = PropertyRentalFileResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: the property was removed or lost the data of its owner, or a customer of the rental was anonymized. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Field kind. Field file: wrong type, too large or already 50 files. Field file_name: missing or too long", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn send_property_rental_file(
    State(state): State<RentalFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<SendPropertyRentalFileQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<PropertyRentalFileResponse>), UseCaseError> {
    require_documents(&actor)?;
    actor.require(WRITE)?;
    let (property_id, rental_id) = in_path(ids)?;
    let Query(query) = query?;
    let file_name = file_name_of_headers(request.headers())?;
    let bytes = Bytes::from_request(request, &state)
        .await
        .map_err(unreadable_file)?;
    let request = SendRentalFileRequest {
        property_id,
        rental_id,
        kind: query.kind.into(),
        file_name,
        bytes: bytes.into(),
    };
    let sent = state.send.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(sent.into())))
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/rentals/{rental_id}/files/{file_id}",
    tag = "property rental",
    operation_id = "removePropertyRentalFile",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("file_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Erased. There is no restore, so the page asks first"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: in an agency, the captor changed meanwhile. refused, with the message to show: what the person may do in the agency changed meanwhile", body = ErrorBody),
    )
)]
async fn remove_property_rental_file(
    State(state): State<RentalFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let (property_id, rental_id, id) = in_path(ids)?;
    let request = RemoveRentalFileRequest {
        property_id,
        rental_id,
        id,
    };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/files/{file_id}/reveals",
    tag = "property rental",
    operation_id = "revealPropertyRentalFile",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("file_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Signed URL valid for 2 minutes; writes an audit record", body = PropertyFileLinkResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 429, description = "More than 60 openings in an hour, counted with the ones of customers' files, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn reveal_property_rental_file(
    State(state): State<RentalFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyFileLinkResponse>, UseCaseError> {
    let (property_id, rental_id, id) = in_path(ids)?;
    let request = RevealRentalFileRequest {
        property_id,
        rental_id,
        id,
    };
    let response = state.reveal.handle(&actor, request).await?;
    Ok(Json(PropertyFileLinkResponse::new(response.data)))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/files/{file_id}/previews",
    tag = "property rental",
    operation_id = "previewPropertyRentalFile",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("file_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The file itself, for the page to draw it small; writes an audit record of its own before the first byte", body = String, content_type = "application/octet-stream"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 429, description = "More than 300 previews in an hour, counted with the ones of customers' files and apart from the openings, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn preview_property_rental_file(
    State(state): State<RentalFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<FilePreview, UseCaseError> {
    let (property_id, rental_id, id) = in_path(ids)?;
    let request = PreviewRentalFileRequest {
        property_id,
        rental_id,
        id,
    };
    Ok(state.preview.handle(&actor, request).await?.data)
}
