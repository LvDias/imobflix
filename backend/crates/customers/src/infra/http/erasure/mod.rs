mod dto;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::multipart::{MultipartError, MultipartRejection};
use axum::extract::rejection::{BytesRejection, JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ClientIp, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ContestErasureBody, ErasureDocumentResponse, ErasureForm, ErasureListResponse,
    ListErasuresQuery, RequestErasureBody, RequestErasureResponseDto,
};
use super::contact::contact_id;
use super::contact_document::unreadable_file;
use crate::application::repositories::traits::ErasureRequestFilter;
use crate::application::usecases::erasure::answer::{
    AnswerErasureRequest, AnswerErasureUseCase, ErasureReply,
};
use crate::application::usecases::erasure::list::ListErasuresUseCase;
use crate::application::usecases::erasure::open_document::OpenErasureDocumentUseCase;
use crate::application::usecases::erasure::request::{
    RequestErasureRequest, RequestErasureUseCase,
};
use crate::context::CustomersContext;
use crate::enterprise::value_objects::{MAX_FILE_BYTES, UploadedFile};
use crate::infra::database::PostgresErasureRequestRepository;

const MAX_TEXT_BYTES: usize = 16 * 1024;

#[derive(OpenApi)]
#[openapi(paths(
    list_erasures,
    open_erasure_document,
    request_erasure,
    contest_erasure,
    attach_erasure,
    cancel_erasure
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ErasureState {
    request: Arc<RequestErasureUseCase>,
    answer: Arc<AnswerErasureUseCase>,
    list: Arc<ListErasuresUseCase>,
    open_document: Arc<OpenErasureDocumentUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let requests = Arc::new(PostgresErasureRequestRepository::new(context.pool.clone()));
    let state = ErasureState {
        request: Arc::new(RequestErasureUseCase {
            requests: requests.clone(),
            passwords: context.passwords.clone(),
            storage: context.storage.clone(),
        }),
        list: Arc::new(ListErasuresUseCase {
            requests: requests.clone(),
        }),
        open_document: Arc::new(OpenErasureDocumentUseCase {
            requests: requests.clone(),
            storage: context.storage.clone(),
            limits: context.limits.clone(),
        }),
        answer: Arc::new(AnswerErasureUseCase {
            requests,
            storage: context.storage.clone(),
        }),
    };
    Router::new()
        .route(
            "/contacts/{id}/erasure-requests",
            post(request_erasure).layer(DefaultBodyLimit::max(MAX_FILE_BYTES + MAX_TEXT_BYTES)),
        )
        .route("/erasure-requests", get(list_erasures))
        .route(
            "/erasure-requests/{id}/attachment/reveals",
            post(open_erasure_document),
        )
        .route("/erasure-requests/{id}/contest", post(contest_erasure))
        .route(
            "/erasure-requests/{id}/attachment",
            post(attach_erasure).layer(DefaultBodyLimit::max(MAX_FILE_BYTES)),
        )
        .route("/erasure-requests/{id}/cancel", post(cancel_erasure))
        .with_state(state)
}

fn request_id(id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    id.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("erasure_request"))
}

fn unreadable_form(error: MultipartError) -> UseCaseError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        UploadedFile::too_large()
    } else {
        UseCaseError::validation("file", "O envio falhou. Tente de novo.")
    }
}

async fn read_form(mut form: Multipart) -> Result<ErasureForm, UseCaseError> {
    let mut read = ErasureForm::default();
    while let Some(field) = form.next_field().await.map_err(unreadable_form)? {
        let name = field.name().unwrap_or_default().to_owned();
        let bytes = field.bytes().await.map_err(unreadable_form)?;
        read.add(&name, bytes.into())?;
    }
    Ok(read)
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/erasure-requests",
    tag = "contact",
    operation_id = "requestErasure",
    params(("id" = Uuid, Path)),
    request_body(content = RequestErasureBody, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "Asked. Nothing is erased before the broker had the days to contest", body = RequestErasureResponseDto),
        (status = 200, description = "Nothing was asked: a closed deal keeps the data until allowed_on", body = RequestErasureResponseDto),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not owner or admin, not an agency, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: it needs no request, one is already open, or the one before fell and this one needs the file", body = ErrorBody),
        (status = 422, description = "Field reason, target, file or current_password", body = ErrorBody),
        (status = 429, description = "Too many wrong passwords", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn request_erasure(
    State(state): State<ErasureState>,
    actor: Actor,
    client_ip: ClientIp,
    id: Result<Path<Uuid>, PathRejection>,
    form: Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, Json<RequestErasureResponseDto>), UseCaseError> {
    let contact_id = contact_id(id)?;
    actor.require("customer:manage")?;
    let form =
        form.map_err(|_| UseCaseError::validation("file", "O envio falhou. Tente de novo."))?;
    let form = read_form(form).await?;
    let request = RequestErasureRequest {
        contact_id,
        target: form.target()?,
        reason: form.reason,
        current_password: form.current_password,
        ip_subject: client_ip.limit_subject(),
        file: form.file,
    };
    let response = state.request.handle(&actor, request).await?;
    let (status, body) = RequestErasureResponseDto::new(response.data);
    Ok((status, Json(body)))
}

async fn answer(
    state: ErasureState,
    actor: Actor,
    id: Uuid,
    reply: ErasureReply,
) -> Result<StatusCode, UseCaseError> {
    let request = AnswerErasureRequest { id, reply };
    state.answer.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/erasure-requests/{id}/contest",
    tag = "contact",
    operation_id = "contestErasure",
    params(("id" = Uuid, Path)),
    request_body = ContestErasureBody,
    responses(
        (status = 204, description = "Contested: without the written request of the person, it falls"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the broker of the request, or not an agency", body = ErrorBody),
        (status = 404, description = "Not found, or of another broker", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: late, already contested, or no longer open", body = ErrorBody),
        (status = 422, description = "Field reason", body = ErrorBody),
    )
)]
async fn contest_erasure(
    State(state): State<ErasureState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ContestErasureBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let id = request_id(id)?;
    let Json(body) = body?;
    let reason = body.reason;
    answer(state, actor, id, ErasureReply::Contest { reason }).await
}

#[utoipa::path(
    post,
    path = "/erasure-requests/{id}/attachment",
    tag = "contact",
    operation_id = "attachErasureDocument",
    params(("id" = Uuid, Path)),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of the written request: PDF, JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 204, description = "Attached. The days to contest still run"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not owner or admin, the broker of the request, or not an agency", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: late, already attached, or no longer open", body = ErrorBody),
        (status = 422, description = "Field file", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn attach_erasure(
    State(state): State<ErasureState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    request: Request,
) -> Result<StatusCode, UseCaseError> {
    let id = request_id(id)?;
    actor.require("customer:manage")?;
    let file: Result<Bytes, BytesRejection> = Bytes::from_request(request, &state).await;
    let file = file.map_err(unreadable_file)?.into();
    answer(state, actor, id, ErasureReply::Attach { file }).await
}

#[utoipa::path(
    post,
    path = "/erasure-requests/{id}/cancel",
    tag = "contact",
    operation_id = "cancelErasure",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "Cancelled; nothing is erased"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not owner or admin, the broker of the request, or not an agency", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "refused: no longer open", body = ErrorBody),
    )
)]
async fn cancel_erasure(
    State(state): State<ErasureState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let id = request_id(id)?;
    answer(state, actor, id, ErasureReply::Cancel).await
}

#[utoipa::path(
    get,
    path = "/erasure-requests",
    tag = "contact",
    operation_id = "listErasures",
    params(ListErasuresQuery),
    responses(
        (status = 200, description = "Newest first. Owner and admin read all of them; a broker, only the ones about what they brought", body = ErasureListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:read, or not an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_erasures(
    State(state): State<ErasureState>,
    actor: Actor,
    query: Result<Query<ListErasuresQuery>, QueryRejection>,
) -> Result<Json<ErasureListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let filter = ErasureRequestFilter {
        status: query.status.map(Into::into),
        contact_id: query.contact_id,
    };
    let response = state.list.handle(&actor, filter, page).await?;
    Ok(Json(ErasureListResponse::new(response.data, response.meta)))
}

#[utoipa::path(
    post,
    path = "/erasure-requests/{id}/attachment/reveals",
    tag = "contact",
    operation_id = "openErasureDocument",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Signed URL valid for 2 minutes; writes an audit record", body = ErasureDocumentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not owner or admin, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found, without a document, or the reader is the broker of the request", body = ErrorBody),
        (status = 429, description = "More than 60 openings in an hour, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn open_erasure_document(
    State(state): State<ErasureState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ErasureDocumentResponse>, UseCaseError> {
    let url = state.open_document.handle(&actor, request_id(id)?).await?;
    Ok(Json(ErasureDocumentResponse::new(url)))
}
