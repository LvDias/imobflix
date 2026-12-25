mod dto;

use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{ErrorBody, PageRequest, SignedInUser, UseCaseError};
use utoipa::OpenApi;

use self::dto::{ListRequestsToAnswerQuery, RequestToAnswerListResponse};
use crate::application::usecases::erasure::to_answer::ListRequestsToAnswerUseCase;
use crate::context::CustomersContext;
use crate::infra::database::PostgresRequestToAnswerRepository;

#[derive(OpenApi)]
#[openapi(paths(list_requests_to_answer))]
pub struct ApiDoc;

pub fn router(context: &CustomersContext) -> Router {
    Router::new()
        .route("/me/requests-to-answer", get(list_requests_to_answer))
        .with_state(Arc::new(ListRequestsToAnswerUseCase {
            requests: Arc::new(PostgresRequestToAnswerRepository::new(
                context.pool.clone(),
                context.encryption.clone(),
                context.properties.clone(),
            )),
            members: context.members.clone(),
        }))
}

#[utoipa::path(
    get,
    path = "/me/requests-to-answer",
    tag = "contact",
    operation_id = "listRequestsToAnswer",
    params(ListRequestsToAnswerQuery),
    responses(
        (status = 200, description = "What customers asked for and only this person can answer, in every account of theirs that is not suspended and in every agency they left, the nearest last day first. It answers also before the terms are accepted, and so do contestErasure, answerCustomerRequest and switchWorkspace", body = RequestToAnswerListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_requests_to_answer(
    State(requests): State<Arc<ListRequestsToAnswerUseCase>>,
    user: SignedInUser,
    query: Result<Query<ListRequestsToAnswerQuery>, QueryRejection>,
) -> Result<Json<RequestToAnswerListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = requests.handle(user.user_id, page).await?;
    Ok(Json(response.into()))
}
