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
use shared_kernel::{Actor, ErrorBody, FilePreview, UseCaseError, file_name_of_headers};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ContactDocumentLinkDto, ContactDocumentListResponse, ContactDocumentResponse,
    ListContactDocumentsQuery, RegisterContactDocumentQuery, RevealContactDocumentResponse,
};
use crate::application::usecases::contact_document::PERMISSION;
use crate::application::usecases::contact_document::list::{
    ListContactDocumentsRequest, ListContactDocumentsUseCase,
};
use crate::application::usecases::contact_document::preview::{
    PreviewContactDocumentRequest, PreviewContactDocumentUseCase,
};
use crate::application::usecases::contact_document::register::{
    RegisterContactDocumentRequest, RegisterContactDocumentUseCase,
};
use crate::application::usecases::contact_document::remove::{
    RemoveContactDocumentRequest, RemoveContactDocumentUseCase,
};
use crate::application::usecases::contact_document::reveal::{
    RevealContactDocumentRequest, RevealContactDocumentUseCase,
};
use crate::context::CustomersContext;
use crate::enterprise::value_objects::{MAX_FILE_BYTES, UploadedFile};
use crate::infra::database::PostgresContactDocumentRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_contact_documents,
    register_contact_document,
    remove_contact_document,
    reveal_contact_document,
    preview_contact_document
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ContactDocumentState {
    list: Arc<ListContactDocumentsUseCase>,
    register: Arc<RegisterContactDocumentUseCase>,
    remove: Arc<RemoveContactDocumentUseCase>,
    reveal: Arc<RevealContactDocumentUseCase>,
    preview: Arc<PreviewContactDocumentUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let documents = Arc::new(PostgresContactDocumentRepository::new(context.pool.clone()));
    let storage = &context.storage;
    let state = ContactDocumentState {
        list: Arc::new(ListContactDocumentsUseCase::new(documents.clone())),
        register: Arc::new(RegisterContactDocumentUseCase::new(
            documents.clone(),
            storage.clone(),
        )),
        remove: Arc::new(RemoveContactDocumentUseCase::new(
            documents.clone(),
            storage.clone(),
        )),
        reveal: Arc::new(RevealContactDocumentUseCase::new(
            documents.clone(),
            storage.clone(),
            context.limits.clone(),
        )),
        preview: Arc::new(PreviewContactDocumentUseCase::new(
            documents,
            storage.clone(),
            context.limits.clone(),
        )),
    };
    Router::new()
        .route(
            "/contact-documents",
            get(list_contact_documents)
                .post(register_contact_document)
                .layer(DefaultBodyLimit::max(MAX_FILE_BYTES)),
        )
        .route("/contact-documents/{id}", delete(remove_contact_document))
        .route(
            "/contact-documents/{id}/reveals",
            post(reveal_contact_document),
        )
        .route(
            "/contact-documents/{id}/previews",
            post(preview_contact_document),
        )
        .with_state(state)
}

fn document_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("contact document"))
}

fn unreadable_file(rejection: BytesRejection) -> UseCaseError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        UploadedFile::too_large()
    } else {
        UseCaseError::validation("file", "O envio falhou. Tente de novo.")
    }
}

#[utoipa::path(
    get,
    path = "/contact-documents",
    tag = "contact document",
    operation_id = "listContactDocuments",
    params(ListContactDocumentsQuery),
    responses(
        (status = 200, description = "Every file of one contact or of one deal, newest first; not paginated, because each has at most 50", body = ContactDocumentListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without customer:document, or no workspace yet", body = ErrorBody),
        (status = 422, description = "Neither or both of contact_id and deal_id", body = ErrorBody),
    )
)]
async fn list_contact_documents(
    State(state): State<ContactDocumentState>,
    actor: Actor,
    query: Result<Query<ListContactDocumentsQuery>, QueryRejection>,
) -> Result<Json<ContactDocumentListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListContactDocumentsRequest {
        owner: query.owner()?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(ContactDocumentListResponse {
        data: response.data.iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/contact-documents",
    tag = "contact document",
    operation_id = "registerContactDocument",
    params(
        RegisterContactDocumentQuery,
        ("X-File-Name" = String, Header, description = "Name of the file, percent-encoded (encodeURIComponent). It is a header because addresses reach logs"),
    ),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a PDF, JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 201, description = "Saved", body = ContactDocumentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without customer:document, or no workspace yet", body = ErrorBody),
        (status = 404, description = "The contact or deal is not in this workspace", body = ErrorBody),
        (status = 409, description = "refused: everybody in the deal was anonymized. server_full, with the message to show: the disk is almost full", body = ErrorBody),
        (status = 422, description = "Field file: wrong type, too large or already 50 files. Field deal_id: the contact is not in the deal", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn register_contact_document(
    State(state): State<ContactDocumentState>,
    actor: Actor,
    query: Result<Query<RegisterContactDocumentQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<ContactDocumentResponse>), UseCaseError> {
    actor.require(PERMISSION)?;
    let Query(query) = query?;
    let file_name = file_name_of_headers(request.headers())?;
    let bytes = Bytes::from_request(request, &state)
        .await
        .map_err(unreadable_file)?;
    let request = RegisterContactDocumentRequest {
        contact_id: query.contact_id,
        deal_id: query.deal_id,
        kind: query.kind.into(),
        file_name,
        bytes: bytes.into(),
    };
    let response = state.register.handle(&actor, request).await?;
    Ok((
        StatusCode::CREATED,
        Json(ContactDocumentResponse {
            data: (&response.data).into(),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/contact-documents/{id}",
    tag = "contact document",
    operation_id = "removeContactDocument",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Removed for good", body = ContactDocumentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without customer:document, or no workspace yet", body = ErrorBody),
        (status = 409, description = "refused: sent by who brought the customer", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn remove_contact_document(
    State(state): State<ContactDocumentState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ContactDocumentResponse>, UseCaseError> {
    let id = document_id(id)?;
    let response = state
        .remove
        .handle(&actor, RemoveContactDocumentRequest { id })
        .await?;
    Ok(Json(ContactDocumentResponse {
        data: (&response.data).into(),
    }))
}

#[utoipa::path(
    post,
    path = "/contact-documents/{id}/reveals",
    tag = "contact document",
    operation_id = "revealContactDocument",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Signed URL valid for 2 minutes; writes an audit record", body = RevealContactDocumentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 429, description = "More than 60 openings in an hour, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn reveal_contact_document(
    State(state): State<ContactDocumentState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<RevealContactDocumentResponse>, UseCaseError> {
    let id = document_id(id)?;
    let response = state
        .reveal
        .handle(&actor, RevealContactDocumentRequest { id })
        .await?;
    Ok(Json(RevealContactDocumentResponse {
        data: ContactDocumentLinkDto { url: response.data },
    }))
}

#[utoipa::path(
    post,
    path = "/contact-documents/{id}/previews",
    tag = "contact document",
    operation_id = "previewContactDocument",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The file itself, for the page to draw it small; writes an audit record of its own before the first byte", body = String, content_type = "application/octet-stream"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 429, description = "More than 300 previews in an hour, counted apart from the openings, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn preview_contact_document(
    State(state): State<ContactDocumentState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<FilePreview, UseCaseError> {
    let id = document_id(id)?;
    let response = state
        .preview
        .handle(&actor, PreviewContactDocumentRequest { id })
        .await?;
    Ok(response.data)
}
