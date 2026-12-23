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
    AssignContactBody, ContactVersionResponse, ListOwnershipReviewsQuery,
    OwnershipReviewListResponse, RestoreContactDataBody, ReviewOwnershipBody,
};
use super::contact::contact_id;
use crate::application::usecases::ownership::assign::{AssignContactRequest, AssignContactUseCase};
use crate::application::usecases::ownership::list_reviews::ListOwnershipReviewsUseCase;
use crate::application::usecases::ownership::restore_data::{
    RestoreContactDataRequest, RestoreContactDataUseCase,
};
use crate::application::usecases::ownership::review::{
    ReviewOwnershipRequest, ReviewOwnershipUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::PostgresOwnershipRepository;

#[derive(OpenApi)]
#[openapi(paths(
    assign_contact,
    restore_contact_data,
    list_ownership_reviews,
    review_ownership
))]
pub struct ApiDoc;

#[derive(Clone)]
struct OwnershipState {
    assign: Arc<AssignContactUseCase>,
    restore: Arc<RestoreContactDataUseCase>,
    list: Arc<ListOwnershipReviewsUseCase>,
    review: Arc<ReviewOwnershipUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let ownership = Arc::new(PostgresOwnershipRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
    ));
    Router::new()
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
    let response = state.list.handle(&actor, page).await?;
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
