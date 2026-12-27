pub mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use shared_kernel::{
    Actor, ErrorBody, FilePreview, MAX_FILE_BYTES, UploadedFile, UseCaseError, file_name_of_headers,
};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    PropertyDocumentListResponse, PropertyDocumentResponse, PropertyFileLinkResponse,
    RegisterPropertyDocumentQuery,
};
use super::property::{desk, property_id};
use crate::application::usecases::document::DocumentDesk;
use crate::application::usecases::document::list::{ListDocumentsRequest, ListDocumentsUseCase};
use crate::application::usecases::document::preview::{
    PreviewDocumentRequest, PreviewDocumentUseCase,
};
use crate::application::usecases::document::register::{
    RegisterDocumentRequest, RegisterDocumentUseCase,
};
use crate::application::usecases::document::remove::{
    RemoveDocumentRequest, RemoveDocumentUseCase,
};
use crate::application::usecases::document::reveal::{
    RevealDocumentRequest, RevealDocumentUseCase,
};
use crate::application::usecases::property::{WRITE, require_documents};
use crate::context::PropertiesContext;
use crate::infra::database::PostgresDocumentRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_property_documents,
    register_property_document,
    remove_property_document,
    reveal_property_document,
    preview_property_document
))]
pub struct ApiDoc;

#[derive(Clone)]
struct DocumentState {
    list: Arc<ListDocumentsUseCase>,
    register: Arc<RegisterDocumentUseCase>,
    remove: Arc<RemoveDocumentUseCase>,
    reveal: Arc<RevealDocumentUseCase>,
    preview: Arc<PreviewDocumentUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = DocumentDesk {
        property_desk: desk(context),
        document_repository: Arc::new(PostgresDocumentRepository::new(context.write_door())),
        storage: context.storage.clone(),
    };
    let limit = context.reveal_limit.clone();
    let state = DocumentState {
        list: Arc::new(ListDocumentsUseCase::new(desk.clone())),
        register: Arc::new(RegisterDocumentUseCase::new(desk.clone())),
        remove: Arc::new(RemoveDocumentUseCase::new(desk.clone())),
        reveal: Arc::new(RevealDocumentUseCase::new(desk.clone(), limit.clone())),
        preview: Arc::new(PreviewDocumentUseCase::new(desk, limit)),
    };
    Router::new()
        .route(
            "/properties/{id}/documents",
            get(list_property_documents)
                .post(register_property_document)
                .layer(DefaultBodyLimit::max(MAX_FILE_BYTES)),
        )
        .route(
            "/properties/{id}/documents/{document_id}",
            delete(remove_property_document),
        )
        .route(
            "/properties/{id}/documents/{document_id}/reveals",
            post(reveal_property_document),
        )
        .route(
            "/properties/{id}/documents/{document_id}/previews",
            post(preview_property_document),
        )
        .with_state(state)
}

fn document_ids(
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<(Uuid, Uuid), UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("property document"))
}

pub fn unreadable_file(rejection: BytesRejection) -> UseCaseError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        UploadedFile::too_large()
    } else {
        UseCaseError::validation("file", "O envio falhou. Tente de novo.")
    }
}

#[utoipa::path(
    get,
    path = "/properties/{id}/documents",
    tag = "property document",
    operation_id = "listPropertyDocuments",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every file of the property, newest first; not paginated, because it has at most 50. The signed file of an authorization is in the authorization", body = PropertyDocumentListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn list_property_documents(
    State(state): State<DocumentState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyDocumentListResponse>, UseCaseError> {
    let request = ListDocumentsRequest {
        property_id: property_id(id)?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(PropertyDocumentListResponse {
        data: response.data.iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/documents",
    tag = "property document",
    operation_id = "registerPropertyDocument",
    params(
        ("id" = Uuid, Path),
        RegisterPropertyDocumentQuery,
        ("X-File-Name" = String, Header, description = "Name of the file, percent-encoded (encodeURIComponent). It is a header because addresses reach logs"),
    ),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a PDF, JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 201, description = "Saved", body = PropertyDocumentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "refused: the property was removed, or lost the data of its owner. server_full, with the message to show: the disk is almost full. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Field file: wrong type, too large or already 50 files. Field file_name: missing or too long", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn register_property_document(
    State(state): State<DocumentState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RegisterPropertyDocumentQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<PropertyDocumentResponse>), UseCaseError> {
    require_documents(&actor)?;
    actor.require(WRITE)?;
    let property_id = property_id(id)?;
    let Query(query) = query?;
    let file_name = file_name_of_headers(request.headers())?;
    let bytes = Bytes::from_request(request, &state)
        .await
        .map_err(unreadable_file)?;
    let request = RegisterDocumentRequest {
        property_id,
        kind: query.kind.into(),
        file_name,
        bytes: bytes.into(),
    };
    let response = state.register.handle(&actor, request).await?;
    let data = (&response.data).into();
    Ok((StatusCode::CREATED, Json(PropertyDocumentResponse { data })))
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/documents/{document_id}",
    tag = "property document",
    operation_id = "removePropertyDocument",
    params(("id" = Uuid, Path), ("document_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Erased. There is no restore"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: in an agency, the captor changed meanwhile. refused, with the message to show: the property was removed or lost the data of its owner, or what the person may do in the agency changed meanwhile", body = ErrorBody),
    )
)]
async fn remove_property_document(
    State(state): State<DocumentState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let (property_id, id) = document_ids(ids)?;
    let request = RemoveDocumentRequest { property_id, id };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/properties/{id}/documents/{document_id}/reveals",
    tag = "property document",
    operation_id = "revealPropertyDocument",
    params(("id" = Uuid, Path), ("document_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Signed URL valid for 2 minutes; writes an audit record", body = PropertyFileLinkResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 429, description = "More than 60 openings in an hour, counted with the ones of customers' files, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn reveal_property_document(
    State(state): State<DocumentState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyFileLinkResponse>, UseCaseError> {
    let (property_id, id) = document_ids(ids)?;
    let request = RevealDocumentRequest { property_id, id };
    let response = state.reveal.handle(&actor, request).await?;
    Ok(Json(PropertyFileLinkResponse::new(response.data)))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/documents/{document_id}/previews",
    tag = "property document",
    operation_id = "previewPropertyDocument",
    params(("id" = Uuid, Path), ("document_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The file itself, for the page to draw it small; writes an audit record of its own before the first byte", body = String, content_type = "application/octet-stream"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 429, description = "More than 300 previews in an hour, counted with the ones of customers' files and apart from the openings, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn preview_property_document(
    State(state): State<DocumentState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<FilePreview, UseCaseError> {
    let (property_id, id) = document_ids(ids)?;
    let request = PreviewDocumentRequest { property_id, id };
    Ok(state.preview.handle(&actor, request).await?.data)
}
