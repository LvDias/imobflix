pub mod dto;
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
    DevelopmentFileListResponse, DevelopmentFileResponse, RegisterDevelopmentFileQuery,
};
use super::development::found;
use super::document::dto::PropertyFileLinkResponse;
use super::document::unreadable_file;
use crate::application::usecases::development_file::DevelopmentFileDesk;
use crate::application::usecases::development_file::list::{
    ListDevelopmentFilesRequest, ListDevelopmentFilesUseCase,
};
use crate::application::usecases::development_file::preview::{
    PreviewDevelopmentFileRequest, PreviewDevelopmentFileUseCase,
};
use crate::application::usecases::development_file::register::{
    RegisterDevelopmentFileRequest, RegisterDevelopmentFileUseCase,
};
use crate::application::usecases::development_file::remove::{
    RemoveDevelopmentFileRequest, RemoveDevelopmentFileUseCase,
};
use crate::application::usecases::development_file::reveal::{
    RevealDevelopmentFileRequest, RevealDevelopmentFileUseCase,
};
use crate::application::usecases::property::WRITE;
use crate::context::PropertiesContext;
use crate::infra::database::PostgresDevelopmentFileRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_development_files,
    register_development_file,
    remove_development_file,
    reveal_development_file,
    preview_development_file
))]
pub struct ApiDoc;

#[derive(Clone)]
struct DevelopmentFileState {
    list: Arc<ListDevelopmentFilesUseCase>,
    register: Arc<RegisterDevelopmentFileUseCase>,
    remove: Arc<RemoveDevelopmentFileUseCase>,
    reveal: Arc<RevealDevelopmentFileUseCase>,
    preview: Arc<PreviewDevelopmentFileUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let files = PostgresDevelopmentFileRepository::new(context.pool.clone());
    let desk = DevelopmentFileDesk {
        property_desk: super::property::desk(context),
        file_repository: Arc::new(files),
        storage: context.storage.clone(),
    };
    let limit = context.reveal_limit.clone();
    let state = DevelopmentFileState {
        list: Arc::new(ListDevelopmentFilesUseCase::new(desk.clone())),
        register: Arc::new(RegisterDevelopmentFileUseCase::new(desk.clone())),
        remove: Arc::new(RemoveDevelopmentFileUseCase::new(desk.clone())),
        reveal: Arc::new(RevealDevelopmentFileUseCase::new(
            desk.clone(),
            limit.clone(),
        )),
        preview: Arc::new(PreviewDevelopmentFileUseCase::new(desk, limit)),
    };
    Router::new()
        .route(
            "/developments/{id}/files",
            get(list_development_files)
                .post(register_development_file)
                .layer(DefaultBodyLimit::max(MAX_FILE_BYTES)),
        )
        .route(
            "/developments/{id}/files/{file_id}",
            delete(remove_development_file),
        )
        .route(
            "/developments/{id}/files/{file_id}/reveals",
            post(reveal_development_file),
        )
        .route(
            "/developments/{id}/files/{file_id}/previews",
            post(preview_development_file),
        )
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/developments/{id}/files",
    tag = "development file",
    operation_id = "listDevelopmentFiles",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every file of the development, newest first; not paginated, because it has at most 50", body = DevelopmentFileListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn list_development_files(
    State(state): State<DevelopmentFileState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DevelopmentFileListResponse>, UseCaseError> {
    let development_id = found(id)?;
    let request = ListDevelopmentFilesRequest { development_id };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(DevelopmentFileListResponse {
        data: response.data.iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/developments/{id}/files",
    tag = "development file",
    operation_id = "registerDevelopmentFile",
    params(
        ("id" = Uuid, Path),
        RegisterDevelopmentFileQuery,
        ("X-File-Name" = String, Header, description = "Name of the file, percent-encoded (encodeURIComponent). It is a header because addresses reach logs"),
    ),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a PDF, JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 201, description = "Saved", body = DevelopmentFileResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused: the development was removed. server_full, with the message to show: the disk is almost full", body = ErrorBody),
        (status = 422, description = "Field file: wrong type, too large or already 50 files. Field file_name: missing or too long", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn register_development_file(
    State(state): State<DevelopmentFileState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RegisterDevelopmentFileQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<DevelopmentFileResponse>), UseCaseError> {
    actor.require(WRITE)?;
    let development_id = found(id)?;
    let Query(query) = query?;
    let file_name = file_name_of_headers(request.headers())?;
    let bytes = Bytes::from_request(request, &state)
        .await
        .map_err(unreadable_file)?;
    let request = RegisterDevelopmentFileRequest {
        development_id,
        kind: query.kind.into(),
        file_name,
        bytes: bytes.into(),
    };
    let response = state.register.handle(&actor, request).await?;
    let data = (&response.data).into();
    Ok((StatusCode::CREATED, Json(DevelopmentFileResponse { data })))
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/files/{file_id}",
    tag = "development file",
    operation_id = "removeDevelopmentFile",
    params(("id" = Uuid, Path), ("file_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Erased. There is no restore"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused: the development was removed meanwhile", body = ErrorBody),
    )
)]
async fn remove_development_file(
    State(state): State<DevelopmentFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let (development_id, id) = found(ids)?;
    let request = RemoveDevelopmentFileRequest { development_id, id };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/developments/{id}/files/{file_id}/reveals",
    tag = "development file",
    operation_id = "revealDevelopmentFile",
    params(("id" = Uuid, Path), ("file_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Signed URL valid for 2 minutes; writes an audit record", body = PropertyFileLinkResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 429, description = "More than 60 openings in an hour, counted with the ones of the other files, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn reveal_development_file(
    State(state): State<DevelopmentFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyFileLinkResponse>, UseCaseError> {
    let (development_id, id) = found(ids)?;
    let request = RevealDevelopmentFileRequest { development_id, id };
    let response = state.reveal.handle(&actor, request).await?;
    Ok(Json(PropertyFileLinkResponse::new(response.data)))
}

#[utoipa::path(
    post,
    path = "/developments/{id}/files/{file_id}/previews",
    tag = "development file",
    operation_id = "previewDevelopmentFile",
    params(("id" = Uuid, Path), ("file_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The file itself, for the page to draw it small; writes an audit record of its own before the first byte", body = String, content_type = "application/octet-stream"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, developments are turned off, or the account is an agency", body = ErrorBody),
        (status = 429, description = "More than 300 previews in an hour, counted with the ones of the other files and apart from the openings, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn preview_development_file(
    State(state): State<DevelopmentFileState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<FilePreview, UseCaseError> {
    let (development_id, id) = found(ids)?;
    let request = PreviewDevelopmentFileRequest { development_id, id };
    Ok(state.preview.handle(&actor, request).await?.data)
}
