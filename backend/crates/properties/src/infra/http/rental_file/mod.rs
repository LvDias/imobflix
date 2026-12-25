// shortcut: read only by the rules of the files, which come next
#[allow(dead_code)]
mod dto;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, MAX_FILE_BYTES, UseCaseError, file_name_of_headers};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    PropertyRentalFileListResponse, PropertyRentalFileResponse, SendPropertyRentalFileQuery,
};
use super::document::dto::PropertyFileLinkResponse;
use crate::application::usecases::property::{WRITE, require_documents};

#[derive(OpenApi)]
#[openapi(paths(
    list_property_rental_files,
    send_property_rental_file,
    remove_property_rental_file,
    reveal_property_rental_file
))]
pub struct ApiDoc;

pub fn router() -> Router {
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
}

/// shortcut: until the rules of the files are here, none exists, and every answer is this one
fn no_file<T, P>(ids: Result<Path<P>, PathRejection>) -> Result<T, UseCaseError> {
    let missing = || UseCaseError::NotFound("property rental file");
    let _ = ids.map_err(|_| missing())?;
    Err(missing())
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
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn list_property_rental_files(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyRentalFileListResponse>, UseCaseError> {
    require_documents(&actor)?;
    no_file(ids)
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
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: the property was removed or lost the data of its owner, or a customer of the rental was anonymized", body = ErrorBody),
        (status = 422, description = "Field kind. Field file: wrong type, too large or already 50 files. Field file_name: missing or too long", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn send_property_rental_file(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<SendPropertyRentalFileQuery>, QueryRejection>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<PropertyRentalFileResponse>), UseCaseError> {
    require_documents(&actor)?;
    actor.require(WRITE)?;
    let _ = query?;
    file_name_of_headers(&headers)?;
    no_file(ids)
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
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn remove_property_rental_file(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    require_documents(&actor)?;
    actor.require(WRITE)?;
    no_file(ids)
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
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 429, description = "More than 60 openings in an hour, counted with the ones of customers' files, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn reveal_property_rental_file(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyFileLinkResponse>, UseCaseError> {
    require_documents(&actor)?;
    no_file(ids)
}
