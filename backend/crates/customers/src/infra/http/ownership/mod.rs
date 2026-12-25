mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AcceptOwnershipBody, AssignContactBody, ContactVersionResponse,
    CreatedOwnershipRequestResponse, ListOwnershipRequestsQuery, ListOwnershipReviewsQuery,
    OwnershipRequestListResponse, OwnershipReviewListResponse, RequestOwnershipBody,
    RestoreContactDataBody, ReviewOwnershipBody,
};
use super::contact::contact_id;
use crate::application::repositories::traits::{OwnershipAnswer, OwnershipRequestFilter};
use crate::application::usecases::ownership::answer_request::{
    AnswerOwnershipRequest, AnswerOwnershipUseCase,
};
use crate::application::usecases::ownership::assign::{AssignContactRequest, AssignContactUseCase};
use crate::application::usecases::ownership::list_requests::ListOwnershipRequestsUseCase;
use crate::application::usecases::ownership::list_reviews::ListOwnershipReviewsUseCase;
use crate::application::usecases::ownership::request::{
    RequestOwnershipRequest, RequestOwnershipUseCase,
};
use crate::application::usecases::ownership::restore_data::{
    RestoreContactDataRequest, RestoreContactDataUseCase,
};
use crate::application::usecases::ownership::review::{
    ReviewOwnershipRequest, ReviewOwnershipUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::{PostgresOwnershipRepository, PostgresOwnershipRequestRepository};

#[derive(OpenApi)]
#[openapi(paths(
    assign_contact,
    restore_contact_data,
    list_ownership_reviews,
    review_ownership,
    request_ownership,
    list_ownership_requests,
    accept_ownership_request,
    refuse_ownership_request,
    cancel_ownership_request
))]
pub struct ApiDoc;

#[derive(Clone)]
struct OwnershipState {
    assign: Arc<AssignContactUseCase>,
    restore: Arc<RestoreContactDataUseCase>,
    list: Arc<ListOwnershipReviewsUseCase>,
    review: Arc<ReviewOwnershipUseCase>,
    request: Arc<RequestOwnershipUseCase>,
    answer: Arc<AnswerOwnershipUseCase>,
    list_requests: Arc<ListOwnershipRequestsUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let ownership = Arc::new(PostgresOwnershipRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
    ));
    let requests = Arc::new(PostgresOwnershipRequestRepository::new(
        context.pool.clone(),
        context.properties.clone(),
    ));
    Router::new()
        .route("/contacts/{id}/ownership-requests", post(request_ownership))
        .route("/ownership-requests", get(list_ownership_requests))
        .route(
            "/ownership-requests/{id}/accept",
            post(accept_ownership_request),
        )
        .route(
            "/ownership-requests/{id}/refuse",
            post(refuse_ownership_request),
        )
        .route(
            "/ownership-requests/{id}/cancel",
            post(cancel_ownership_request),
        )
        .route("/contacts/{id}/assignee", put(assign_contact))
        .route("/contacts/{id}/restore-data", post(restore_contact_data))
        .route("/contacts/ownership-reviews", get(list_ownership_reviews))
        .route("/contacts/{id}/ownership-review", post(review_ownership))
        .with_state(OwnershipState {
            assign: Arc::new(AssignContactUseCase::new(
                ownership.clone(),
                context.members.clone(),
            )),
            restore: Arc::new(RestoreContactDataUseCase::new(ownership.clone())),
            list: Arc::new(ListOwnershipReviewsUseCase::new(ownership.clone())),
            review: Arc::new(ReviewOwnershipUseCase::new(ownership)),
            request: Arc::new(RequestOwnershipUseCase::new(
                requests.clone(),
                context.members.clone(),
            )),
            answer: Arc::new(AnswerOwnershipUseCase::new(requests.clone())),
            list_requests: Arc::new(ListOwnershipRequestsUseCase::new(requests)),
        })
}

#[utoipa::path(
    put,
    path = "/contacts/{id}/assignee",
    tag = "contact",
    operation_id = "assignContact",
    params(("id" = Uuid, Path)),
    request_body = AssignContactBody,
    responses(
        (status = 200, description = "Only in an agency. Who brought the contact does not change; the one before loses the access they had only by this", body = ContactVersionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not owner or admin, or not an agency", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: changed meanwhile; refused: this person already attends another contact with the same document, so merge the two", body = ErrorBody),
        (status = 422, description = "Field assignee_id: not an active member", body = ErrorBody),
    )
)]
async fn assign_contact(
    State(state): State<OwnershipState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AssignContactBody>, JsonRejection>,
) -> Result<Json<ContactVersionResponse>, UseCaseError> {
    let id = contact_id(id)?;
    let Json(body) = body?;
    let request = AssignContactRequest {
        id,
        version: body.version,
        assignee_id: body.assignee_id,
    };
    let response = state.assign.handle(&actor, request).await?;
    Ok(Json(ContactVersionResponse::new(id, response.version)))
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/restore-data",
    tag = "contact",
    operation_id = "restoreContactData",
    params(("id" = Uuid, Path)),
    request_body = RestoreContactDataBody,
    responses(
        (status = 200, description = "The block is again as who brought the contact had filled it. The value is not in the answer", body = ContactVersionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:write, or document or rg without customer:document", body = ErrorBody),
        (status = 404, description = "Not found, or not visible to this person", body = ErrorBody),
        (status = 409, description = "conflict: changed meanwhile; refused: no value of this person is kept for the block", body = ErrorBody),
        (status = 422, description = "The value is no longer accepted, as a document that is in another contact", body = ErrorBody),
    )
)]
async fn restore_contact_data(
    State(state): State<OwnershipState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RestoreContactDataBody>, JsonRejection>,
) -> Result<Json<ContactVersionResponse>, UseCaseError> {
    let id = contact_id(id)?;
    let Json(body) = body?;
    let request = RestoreContactDataRequest {
        id,
        version: body.version,
        block: body.block.into(),
    };
    let response = state.restore.handle(&actor, request).await?;
    Ok(Json(ContactVersionResponse::new(
        id,
        response.data.version(),
    )))
}

#[utoipa::path(
    get,
    path = "/contacts/ownership-reviews",
    tag = "contact",
    operation_id = "listOwnershipReviews",
    params(ListOwnershipReviewsQuery),
    responses(
        (status = 200, description = "Newest first: contacts somebody says they brought, not reviewed yet or that became repeated after the review", body = OwnershipReviewListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not owner or admin, or not an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_ownership_reviews(
    State(state): State<OwnershipState>,
    actor: Actor,
    query: Result<Query<ListOwnershipReviewsQuery>, QueryRejection>,
) -> Result<Json<OwnershipReviewListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state.list.handle(&actor, query.owner_id, page).await?;
    Ok(Json(OwnershipReviewListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/ownership-review",
    tag = "contact",
    operation_id = "reviewOwnership",
    params(("id" = Uuid, Path)),
    request_body = ReviewOwnershipBody,
    responses(
        (status = 204, description = "Reviewed; nothing else changes"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not owner or admin, or not an agency", body = ErrorBody),
        (status = 404, description = "Not found, or a contact of the agency", body = ErrorBody),
    )
)]
async fn review_ownership(
    State(state): State<OwnershipState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ReviewOwnershipBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let id = contact_id(id)?;
    let Json(body) = body?;
    let request = ReviewOwnershipRequest {
        id,
        as_repeated: body.is_repeated,
    };
    state.review.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/contacts/{id}/ownership-requests",
    tag = "contact",
    operation_id = "requestOwnership",
    params(("id" = Uuid, Path)),
    request_body = RequestOwnershipBody,
    responses(
        (status = 201, description = "Asks to change who brought the contact: from the broker to the agency, or from the agency to the person in charge. Nothing changes until the other side accepts", body = CreatedOwnershipRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:write, not an agency, or a colleague who neither brought nor manages the contact", body = ErrorBody),
        (status = 404, description = "Not found, or not visible to this person", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: a request is already open, nobody is in charge of the contact, nobody else could answer, or the other side already has a contact with the same document", body = ErrorBody),
        (status = 422, description = "Field reason", body = ErrorBody),
    )
)]
async fn request_ownership(
    State(state): State<OwnershipState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RequestOwnershipBody>, JsonRejection>,
) -> Result<(StatusCode, Json<CreatedOwnershipRequestResponse>), UseCaseError> {
    let contact_id = contact_id(id)?;
    let Json(body) = body?;
    let request = RequestOwnershipRequest {
        contact_id,
        reason: body.reason,
    };
    let response = state.request.handle(&actor, request).await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedOwnershipRequestResponse::new(response.id)),
    ))
}

#[utoipa::path(
    get,
    path = "/ownership-requests",
    tag = "contact",
    operation_id = "listOwnershipRequests",
    params(ListOwnershipRequestsQuery),
    responses(
        (status = 200, description = "Newest first: every one to owner and admin, only their own to a broker", body = OwnershipRequestListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:read, or not an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_ownership_requests(
    State(state): State<OwnershipState>,
    actor: Actor,
    query: Result<Query<ListOwnershipRequestsQuery>, QueryRejection>,
) -> Result<Json<OwnershipRequestListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let filter = OwnershipRequestFilter {
        status: query.status.map(Into::into),
        is_answerable: query.answerable.unwrap_or(false),
    };
    let response = state.list_requests.handle(&actor, filter, page).await?;
    Ok(Json(OwnershipRequestListResponse::new(
        response.data,
        response.meta,
    )))
}

async fn answer(
    state: &OwnershipState,
    actor: &Actor,
    id: Result<Path<Uuid>, PathRejection>,
    answer: OwnershipAnswer,
) -> Result<StatusCode, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("ownership_request"))?;
    let request = AnswerOwnershipRequest { id, answer };
    state.answer.handle(actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/ownership-requests/{id}/accept",
    tag = "contact",
    operation_id = "acceptOwnershipRequest",
    params(("id" = Uuid, Path)),
    request_body = AcceptOwnershipBody,
    responses(
        (status = 204, description = "Who brought the contact changes now. The person in charge does not"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:write, not an agency, or this person is not who may do it", body = ErrorBody),
        (status = 404, description = "Not found, or not visible to this person", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: the request is no longer open, or the other side already has a contact with the same document; conflict: the contact changed since it was shown, for example who is in charge; nothing was accepted, read it again", body = ErrorBody),
        (status = 422, description = "No version", body = ErrorBody),
    )
)]
async fn accept_ownership_request(
    State(state): State<OwnershipState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AcceptOwnershipBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Json(body) = body?;
    let accept = OwnershipAnswer::Accept {
        contact_version: body.version,
    };
    answer(&state, &actor, id, accept).await
}

#[utoipa::path(
    post,
    path = "/ownership-requests/{id}/refuse",
    tag = "contact",
    operation_id = "refuseOwnershipRequest",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "Refused; nothing else changes"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:write, not an agency, or this person is not who may do it", body = ErrorBody),
        (status = 404, description = "Not found, or not visible to this person", body = ErrorBody),
        (status = 409, description = "refused: the request is no longer open", body = ErrorBody),
    )
)]
async fn refuse_ownership_request(
    State(state): State<OwnershipState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    answer(&state, &actor, id, OwnershipAnswer::Refuse).await
}

#[utoipa::path(
    post,
    path = "/ownership-requests/{id}/cancel",
    tag = "contact",
    operation_id = "cancelOwnershipRequest",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "Only who asked cancels; nothing else changes"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:write, not an agency, or this person is not who may do it", body = ErrorBody),
        (status = 404, description = "Not found, or not visible to this person", body = ErrorBody),
        (status = 409, description = "refused: the request is no longer open", body = ErrorBody),
    )
)]
async fn cancel_ownership_request(
    State(state): State<OwnershipState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    answer(&state, &actor, id, OwnershipAnswer::Cancel).await
}
