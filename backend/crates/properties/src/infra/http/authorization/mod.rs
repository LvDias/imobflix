pub(super) mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::multipart::{MultipartError, MultipartRejection};
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Path, Query, Request, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{
    Actor, ErrorBody, MAX_FILE_BYTES, UploadedFile, UseCaseError, file_name_of_headers,
};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    CorrectPropertyAuthorizationBody, EndPropertyAuthorizationBody,
    PropertyAuthorizationChangeListResponse, PropertyAuthorizationListResponse,
    PropertyAuthorizationNoticeListResponse, PropertyAuthorizationResponse,
    PropertyAuthorizationSituationResponse, PropertyAuthorizationTerms,
    RegisterPropertyAuthorizationForm, RegisterPropertyAuthorizationQuery,
    SendPropertyAuthorizationFileQuery, date,
};
use super::document::dto::PropertyFileLinkResponse;
use super::document::unreadable_file;
use super::owner::owner_repository;
use super::property::dto::PropertyPageQuery;
use super::property::{desk, page, property_id};
use crate::application::usecases::authorization::correct::{
    CorrectAuthorizationRequest, CorrectAuthorizationUseCase,
};
use crate::application::usecases::authorization::end::{
    EndAuthorizationRequest, EndAuthorizationUseCase,
};
use crate::application::usecases::authorization::get_situation::{
    GetAuthorizationSituationRequest, GetAuthorizationSituationUseCase,
};
use crate::application::usecases::authorization::list::{
    ListAuthorizationsRequest, ListAuthorizationsUseCase,
};
use crate::application::usecases::authorization::list_changes::{
    ListAuthorizationChangesRequest, ListAuthorizationChangesUseCase,
};
use crate::application::usecases::authorization::list_notices::{
    ListAuthorizationNoticesRequest, ListAuthorizationNoticesUseCase,
};
use crate::application::usecases::authorization::register::{
    RegisterAuthorizationRequest, RegisterAuthorizationUseCase,
};
use crate::application::usecases::authorization::reveal::{
    RevealAuthorizationFileRequest, RevealAuthorizationFileUseCase,
};
use crate::application::usecases::authorization::send_file::{
    SendAuthorizationFileRequest, SendAuthorizationFileUseCase,
};
use crate::application::usecases::authorization::{AuthorizationDesk, SentFile};
use crate::application::usecases::property::{WRITE, require_documents};
use crate::context::PropertiesContext;
use crate::infra::database::PostgresAuthorizationRepository;

const MAX_TERMS_BYTES: usize = 16 * 1024;

#[derive(OpenApi)]
#[openapi(paths(
    list_property_authorizations,
    register_property_authorization,
    get_property_authorization_situation,
    correct_property_authorization,
    send_property_authorization_file,
    reveal_property_authorization_file,
    end_property_authorization,
    list_property_authorization_changes,
    list_property_authorization_notices
))]
pub struct ApiDoc;

#[derive(Clone)]
struct AuthorizationState {
    list: Arc<ListAuthorizationsUseCase>,
    register: Arc<RegisterAuthorizationUseCase>,
    get_situation: Arc<GetAuthorizationSituationUseCase>,
    correct: Arc<CorrectAuthorizationUseCase>,
    send_file: Arc<SendAuthorizationFileUseCase>,
    reveal: Arc<RevealAuthorizationFileUseCase>,
    end: Arc<EndAuthorizationUseCase>,
    list_changes: Arc<ListAuthorizationChangesUseCase>,
    list_notices: Arc<ListAuthorizationNoticesUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = AuthorizationDesk {
        property_desk: desk(context),
        authorization_repository: Arc::new(PostgresAuthorizationRepository::new(
            context.write_door(),
            context.owner_lock.clone(),
        )),
        owner_repository: owner_repository(context),
        owner_directory: context.owners.clone(),
        storage: context.storage.clone(),
    };
    let limit = context.reveal_limit.clone();
    let state = AuthorizationState {
        list: Arc::new(ListAuthorizationsUseCase::new(desk.clone())),
        register: Arc::new(RegisterAuthorizationUseCase::new(desk.clone())),
        get_situation: Arc::new(GetAuthorizationSituationUseCase::new(desk.clone())),
        correct: Arc::new(CorrectAuthorizationUseCase::new(desk.clone())),
        send_file: Arc::new(SendAuthorizationFileUseCase::new(desk.clone())),
        end: Arc::new(EndAuthorizationUseCase::new(desk.clone())),
        list_changes: Arc::new(ListAuthorizationChangesUseCase::new(desk.clone())),
        list_notices: Arc::new(ListAuthorizationNoticesUseCase::new(desk.clone())),
        reveal: Arc::new(RevealAuthorizationFileUseCase::new(desk, limit)),
    };
    Router::new()
        .route(
            "/properties/authorization-notices",
            get(list_property_authorization_notices),
        )
        .route(
            "/properties/{id}/authorizations",
            get(list_property_authorizations)
                .post(register_property_authorization)
                .layer(DefaultBodyLimit::max(MAX_FILE_BYTES + MAX_TERMS_BYTES)),
        )
        .route(
            "/properties/{id}/authorizations/situation",
            get(get_property_authorization_situation),
        )
        .route(
            "/properties/{id}/authorizations/{authorization_id}",
            put(correct_property_authorization),
        )
        .route(
            "/properties/{id}/authorizations/{authorization_id}/file",
            post(send_property_authorization_file).layer(DefaultBodyLimit::max(MAX_FILE_BYTES)),
        )
        .route(
            "/properties/{id}/authorizations/{authorization_id}/file/reveals",
            post(reveal_property_authorization_file),
        )
        .route(
            "/properties/{id}/authorizations/{authorization_id}/ending",
            post(end_property_authorization),
        )
        .route(
            "/properties/{id}/authorizations/{authorization_id}/changes",
            get(list_property_authorization_changes),
        )
        .with_state(state)
}

fn authorization_ids(
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<(Uuid, Uuid), UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("property authorization"))
}

fn unread() -> UseCaseError {
    UseCaseError::validation("file", "O envio falhou. Tente de novo.")
}

fn unreadable_form(error: MultipartError) -> UseCaseError {
    match error.status() {
        StatusCode::PAYLOAD_TOO_LARGE => UploadedFile::too_large(),
        _ => unread(),
    }
}

async fn read_form(
    form: Result<Multipart, MultipartRejection>,
) -> Result<(PropertyAuthorizationTerms, Option<SentFile>), UseCaseError> {
    let mut form = form.map_err(|_| unread())?;
    let (mut terms, mut file) = (None, None);
    while let Some(field) = form.next_field().await.map_err(unreadable_form)? {
        let name = field.name().unwrap_or_default().to_owned();
        let file_name = field.file_name().unwrap_or_default().to_owned();
        let bytes = field.bytes().await.map_err(unreadable_form)?;
        match name.as_str() {
            "terms" => terms = Some(Json::from_bytes(&bytes)?.0),
            "file" => {
                file = Some(SentFile {
                    file_name,
                    bytes: bytes.into(),
                });
            }
            _ => return Err(unread()),
        }
    }
    Ok((terms.ok_or_else(unread)?, file))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/authorizations",
    tag = "property authorization",
    operation_id = "listPropertyAuthorizations",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every one, the last to start first; not paginated, because a property has at most 100", body = PropertyAuthorizationListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn list_property_authorizations(
    State(state): State<AuthorizationState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyAuthorizationListResponse>, UseCaseError> {
    let request = ListAuthorizationsRequest {
        property_id: property_id(id)?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/authorizations",
    tag = "property authorization",
    operation_id = "registerPropertyAuthorization",
    params(("id" = Uuid, Path), RegisterPropertyAuthorizationQuery),
    request_body(content = RegisterPropertyAuthorizationForm, content_type = "multipart/form-data"),
    responses(
        (status = 201, description = "Saved, with the file when it came. It takes the place of the current one of the same purpose from its start", body = PropertyAuthorizationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "refused: the property was removed, lost the data of its owner, or already has 100, or, in an agency, who was sent by a reference cannot enter now. server_full, with the message to show: the disk is almost full", body = ErrorBody),
        (status = 422, description = "Field signer_ids (also when the property has no owner), given_to, purpose, exclusive_until, starts_on, ends_on, fee, file or file_name. Nothing was saved. In the own property of a broker, also a customer that they did not bring, with the message to show", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn register_property_authorization(
    State(state): State<AuthorizationState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RegisterPropertyAuthorizationQuery>, QueryRejection>,
    request: Request,
) -> Result<(StatusCode, Json<PropertyAuthorizationResponse>), UseCaseError> {
    require_documents(&actor)?;
    actor.require(WRITE)?;
    let property_id = property_id(id)?;
    let Query(query) = query?;
    let (terms, file) = read_form(Multipart::from_request(request, &state).await).await?;
    let request = RegisterAuthorizationRequest {
        property_id,
        action_id: query.action_id,
        form: terms.form()?,
        file,
    };
    let response = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/authorizations/situation",
    tag = "property authorization",
    operation_id = "getPropertyAuthorizationSituation",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "All that who only reads properties may know of the authorizations", body = PropertyAuthorizationSituationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn get_property_authorization_situation(
    State(state): State<AuthorizationState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyAuthorizationSituationResponse>, UseCaseError> {
    let request = GetAuthorizationSituationRequest {
        property_id: property_id(id)?,
    };
    let response = state.get_situation.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/properties/{id}/authorizations/{authorization_id}",
    tag = "property authorization",
    operation_id = "correctPropertyAuthorization",
    params(("id" = Uuid, Path), ("authorization_id" = Uuid, Path)),
    request_body = CorrectPropertyAuthorizationBody,
    responses(
        (status = 200, description = "Corrected. The history keeps the names of the fields", body = PropertyAuthorizationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: changed after the page was read. refused, with the message to show: another one took its place, or the property is closed", body = ErrorBody),
        (status = 422, description = "The fields of the registration. Who already gave it may stay after leaving the property, and who the person does not see cannot be taken out", body = ErrorBody),
    )
)]
async fn correct_property_authorization(
    State(state): State<AuthorizationState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<CorrectPropertyAuthorizationBody>, JsonRejection>,
) -> Result<Json<PropertyAuthorizationResponse>, UseCaseError> {
    let (property_id, id) = authorization_ids(ids)?;
    let Json(body) = body?;
    let request = CorrectAuthorizationRequest {
        property_id,
        id,
        version: body.version,
        form: body.terms.form()?,
    };
    let response = state.correct.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/authorizations/{authorization_id}/file",
    tag = "property authorization",
    operation_id = "sendPropertyAuthorizationFile",
    params(
        ("id" = Uuid, Path),
        ("authorization_id" = Uuid, Path),
        SendPropertyAuthorizationFileQuery,
        ("X-File-Name" = String, Header, description = "Name of the file, percent-encoded (encodeURIComponent). It is a header because addresses reach logs"),
    ),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of a PDF, JPG, PNG or WebP up to 20 MB"),
    responses(
        (status = 200, description = "Saved. The one before it was erased", body = PropertyAuthorizationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: changed after the page was read. refused, with the message to show: the property is closed. server_full, with the message to show: the disk is almost full. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Field replaces_file: there is one already, and nobody confirmed. Field file: wrong type or too large. Field file_name: missing or too long", body = ErrorBody),
        (status = 429, description = "Too many files today or at the same time, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn send_property_authorization_file(
    State(state): State<AuthorizationState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<SendPropertyAuthorizationFileQuery>, QueryRejection>,
    request: Request,
) -> Result<Json<PropertyAuthorizationResponse>, UseCaseError> {
    require_documents(&actor)?;
    actor.require(WRITE)?;
    let (property_id, id) = authorization_ids(ids)?;
    let Query(query) = query?;
    let file_name = file_name_of_headers(request.headers())?;
    let bytes = Bytes::from_request(request, &state)
        .await
        .map_err(unreadable_file)?;
    let request = SendAuthorizationFileRequest {
        property_id,
        id,
        version: query.version,
        replaces_file: query.replaces_file,
        file: SentFile {
            file_name,
            bytes: bytes.into(),
        },
    };
    let response = state.send_file.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/authorizations/{authorization_id}/file/reveals",
    tag = "property authorization",
    operation_id = "revealPropertyAuthorizationFile",
    params(("id" = Uuid, Path), ("authorization_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Signed URL valid for 2 minutes; writes an audit record", body = PropertyFileLinkResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace or without a file, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 429, description = "More than 60 openings in an hour, counted with the ones of customers' files, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn reveal_property_authorization_file(
    State(state): State<AuthorizationState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyFileLinkResponse>, UseCaseError> {
    let (property_id, id) = authorization_ids(ids)?;
    let request = RevealAuthorizationFileRequest { property_id, id };
    let response = state.reveal.handle(&actor, request).await?;
    Ok(Json(PropertyFileLinkResponse::new(response.data)))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/authorizations/{authorization_id}/ending",
    tag = "property authorization",
    operation_id = "endPropertyAuthorization",
    params(("id" = Uuid, Path), ("authorization_id" = Uuid, Path)),
    request_body = EndPropertyAuthorizationBody,
    responses(
        (status = 200, description = "Ended after last_day, which is still in force. The file stays", body = PropertyAuthorizationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: changed after the page was read. refused, with the message to show: it has not started, another one took its place, or the property is closed. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Field last_day: before the start or after the end", body = ErrorBody),
    )
)]
async fn end_property_authorization(
    State(state): State<AuthorizationState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<EndPropertyAuthorizationBody>, JsonRejection>,
) -> Result<Json<PropertyAuthorizationResponse>, UseCaseError> {
    let (property_id, id) = authorization_ids(ids)?;
    let Json(body) = body?;
    let request = EndAuthorizationRequest {
        property_id,
        id,
        version: body.version,
        last_day: date("last_day", &body.last_day)?,
    };
    let response = state.end.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/authorizations/{authorization_id}/changes",
    tag = "property authorization",
    operation_id = "listPropertyAuthorizationChanges",
    params(("id" = Uuid, Path), ("authorization_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "Newest first", body = PropertyAuthorizationChangeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid page", body = ErrorBody),
    )
)]
async fn list_property_authorization_changes(
    State(state): State<AuthorizationState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyAuthorizationChangeListResponse>, UseCaseError> {
    let (property_id, id) = authorization_ids(ids)?;
    let request = ListAuthorizationChangesRequest {
        property_id,
        id,
        page: page(query)?,
    };
    let response = state.list_changes.handle(&actor, request).await?;
    Ok(Json(PropertyAuthorizationChangeListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    get,
    path = "/properties/authorization-notices",
    tag = "property authorization",
    operation_id = "listPropertyAuthorizationNotices",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "For Início: what ended, or ends in up to 30 days, of available and reserved properties, the first to end first. Not the ones without an end, replaced or ended by hand", body = PropertyAuthorizationNoticeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid page", body = ErrorBody),
    )
)]
async fn list_property_authorization_notices(
    State(state): State<AuthorizationState>,
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyAuthorizationNoticeListResponse>, UseCaseError> {
    let request = ListAuthorizationNoticesRequest { page: page(query)? };
    let response = state.list_notices.handle(&actor, request).await?;
    Ok(Json(PropertyAuthorizationNoticeListResponse::new(
        response.data,
        response.today,
        response.meta,
    )))
}
