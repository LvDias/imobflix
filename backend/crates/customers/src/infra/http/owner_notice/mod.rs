mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;

use self::dto::{ListOwnerNoticesQuery, MarkOwnerNoticesSeenBody, OwnerNoticeListResponse};
use crate::application::usecases::owner_notice::list::{
    ListOwnerNoticesRequest, ListOwnerNoticesUseCase,
};
use crate::application::usecases::owner_notice::mark_seen::{
    MarkOwnerNoticesSeenRequest, MarkOwnerNoticesSeenUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::PostgresOwnerNoticeRepository;

#[derive(OpenApi)]
#[openapi(paths(list_owner_notices, mark_owner_notices_seen))]
pub struct ApiDoc;

#[derive(Clone)]
struct OwnerNoticeState {
    list: Arc<ListOwnerNoticesUseCase>,
    mark_seen: Arc<MarkOwnerNoticesSeenUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let notices = Arc::new(PostgresOwnerNoticeRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
    ));
    Router::new()
        .route("/owner-notices", get(list_owner_notices))
        .route("/owner-notices/seen", post(mark_owner_notices_seen))
        .with_state(OwnerNoticeState {
            list: Arc::new(ListOwnerNoticesUseCase::new(
                notices.clone(),
                context.property_directory.clone(),
            )),
            mark_seen: Arc::new(MarkOwnerNoticesSeenUseCase::new(notices)),
        })
}

#[utoipa::path(
    get,
    path = "/owner-notices",
    tag = "contact",
    operation_id = "listOwnerNotices",
    params(ListOwnerNoticesQuery),
    responses(
        (status = 200, description = "What other people did to the contacts the reader brought and to the properties of their own that they capture, newest first. Only their own, also for owner and admin", body = OwnerNoticeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:read, or not an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_owner_notices(
    State(state): State<OwnerNoticeState>,
    actor: Actor,
    query: Result<Query<ListOwnerNoticesQuery>, QueryRejection>,
) -> Result<Json<OwnerNoticeListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListOwnerNoticesRequest {
        only_unseen: query.unseen.unwrap_or(false),
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(OwnerNoticeListResponse::new(
        response.data,
        response.meta,
    )))
}

#[utoipa::path(
    post,
    path = "/owner-notices/seen",
    tag = "contact",
    operation_id = "markOwnerNoticesSeen",
    request_body = MarkOwnerNoticesSeenBody,
    responses(
        (status = 204, description = "Marked. An id that is not of the reader is ignored"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No customer:read, or not an agency", body = ErrorBody),
        (status = 422, description = "Field ids: more than 100", body = ErrorBody),
    )
)]
async fn mark_owner_notices_seen(
    State(state): State<OwnerNoticeState>,
    actor: Actor,
    body: Result<Json<MarkOwnerNoticesSeenBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Json(body) = body?;
    let request = MarkOwnerNoticesSeenRequest { ids: body.ids };
    state.mark_seen.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}
