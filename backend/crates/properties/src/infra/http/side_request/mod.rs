mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ListPropertySideRequestsQuery, OpenPropertySideRequestBody, PropertySideRequestListResponse,
    PropertySideRequestResponse,
};
use super::property::{desk, property_id};
use crate::application::usecases::side_request::SideRequestDesk;
use crate::application::usecases::side_request::accept::{
    AcceptSideRequestRequest, AcceptSideRequestUseCase,
};
use crate::application::usecases::side_request::close::{
    CloseSideRequestRequest, CloseSideRequestUseCase, Closing,
};
use crate::application::usecases::side_request::list::{
    ListSideRequestsRequest, ListSideRequestsUseCase,
};
use crate::application::usecases::side_request::open::{
    OpenSideRequestRequest, OpenSideRequestUseCase,
};
use crate::context::PropertiesContext;
use crate::infra::database::PostgresSideRequestRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_property_side_requests,
    open_property_side_request,
    accept_property_side_request,
    refuse_property_side_request,
    cancel_property_side_request
))]
pub struct ApiDoc;

#[derive(Clone)]
struct SideRequestState {
    list: Arc<ListSideRequestsUseCase>,
    open: Arc<OpenSideRequestUseCase>,
    accept: Arc<AcceptSideRequestUseCase>,
    close: Arc<CloseSideRequestUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let (door, lock) = (context.write_door(), context.owner_lock.clone());
    let desk = SideRequestDesk {
        property_desk: desk(context),
        side_request_repository: Arc::new(PostgresSideRequestRepository::new(door, lock)),
        member_directory: context.members.clone(),
    };
    Router::new()
        .route(
            "/properties/side-requests",
            get(list_property_side_requests),
        )
        .route(
            "/properties/{id}/side-requests",
            post(open_property_side_request),
        )
        .route(
            "/properties/{id}/side-requests/{request_id}/accept",
            post(accept_property_side_request),
        )
        .route(
            "/properties/{id}/side-requests/{request_id}/refuse",
            post(refuse_property_side_request),
        )
        .route(
            "/properties/{id}/side-requests/{request_id}/cancel",
            post(cancel_property_side_request),
        )
        .with_state(SideRequestState {
            list: Arc::new(ListSideRequestsUseCase::new(desk.clone())),
            open: Arc::new(OpenSideRequestUseCase::new(desk.clone())),
            accept: Arc::new(AcceptSideRequestUseCase::new(desk.clone())),
            close: Arc::new(CloseSideRequestUseCase::new(desk)),
        })
}

type RequestPath = Result<Path<(Uuid, Uuid)>, PathRejection>;

fn ids(path: RequestPath) -> Result<(Uuid, Uuid), UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("side_request"))
}

#[utoipa::path(
    get,
    path = "/properties/side-requests",
    tag = "property",
    operation_id = "listPropertySideRequests",
    params(ListPropertySideRequestsQuery),
    responses(
        (status = 200, description = "Requests that a property moves between the agency and its captor. The open ones first, then the last asked. Only of the properties that who reads sees whole, and never of a removed one. Empty in an individual account", body = PropertySideRequestListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_side_requests(
    State(state): State<SideRequestState>,
    actor: Actor,
    query: Result<Query<ListPropertySideRequestsQuery>, QueryRejection>,
) -> Result<Json<PropertySideRequestListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListSideRequestsRequest {
        property_id: query.property_id,
        status: query.status.map(Into::into),
        is_answerable: query.answerable.unwrap_or(false),
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = state.list.handle(&actor, request).await?;
    let (data, meta) = (response.data, response.meta);
    Ok(Json(PropertySideRequestListResponse::new(data, meta)))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/side-requests",
    tag = "property",
    operation_id = "openPropertySideRequest",
    params(("id" = Uuid, Path)),
    request_body = OpenPropertySideRequestBody,
    responses(
        (status = 201, description = "Asked. The captor asks who manages the agency, and any other who manages it asks the captor. The property stays where it is until the other side accepts, and its version does not change", body = PropertySideRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet, or an individual account", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or who asks does not see the whole property", body = ErrorBody),
        (status = 409, description = "conflict: the property already is on that side, or somebody changed it meanwhile. refused, with the message to show: there already is an open one, the property has no captor, nobody else could answer, the data of its owner was erased, or it cannot change side now. This last one never says why", body = ErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
    )
)]
async fn open_property_side_request(
    State(state): State<SideRequestState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<OpenPropertySideRequestBody>, JsonRejection>,
) -> Result<(StatusCode, Json<PropertySideRequestResponse>), UseCaseError> {
    let property_id = property_id(id)?;
    let Json(body) = body?;
    let request = OpenSideRequestRequest {
        property_id,
        belongs_to: body.belongs_to.into(),
    };
    let response = state.open.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/side-requests/{request_id}/accept",
    tag = "property",
    operation_id = "acceptPropertySideRequest",
    params(("id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The property changed side, with a new version and a line in its history", body = PropertySideRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or not who answers this one", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or who asks does not see the whole property", body = ErrorBody),
        (status = 409, description = "conflict: somebody changed the property meanwhile. refused, with the message to show: it is no longer open, or the property cannot change side now, which never says why", body = ErrorBody),
    )
)]
async fn accept_property_side_request(
    State(state): State<SideRequestState>,
    actor: Actor,
    path: RequestPath,
) -> Result<Json<PropertySideRequestResponse>, UseCaseError> {
    let (property_id, id) = ids(path)?;
    let request = AcceptSideRequestRequest { property_id, id };
    let response = state.accept.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/side-requests/{request_id}/refuse",
    tag = "property",
    operation_id = "refusePropertySideRequest",
    params(("id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Refused. The property stays where it is", body = PropertySideRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or not who answers this one", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or who asks does not see the whole property", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: it is no longer open. conflict: somebody changed the property meanwhile", body = ErrorBody),
    )
)]
async fn refuse_property_side_request(
    State(state): State<SideRequestState>,
    actor: Actor,
    path: RequestPath,
) -> Result<Json<PropertySideRequestResponse>, UseCaseError> {
    close(&state, &actor, path, Closing::Refuse).await
}

#[utoipa::path(
    post,
    path = "/properties/{id}/side-requests/{request_id}/cancel",
    tag = "property",
    operation_id = "cancelPropertySideRequest",
    params(("id" = Uuid, Path), ("request_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Cancelled by who asked. The property stays where it is", body = PropertySideRequestResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or not who asked", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or who asks does not see the whole property", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: it is no longer open. conflict: somebody changed the property meanwhile", body = ErrorBody),
    )
)]
async fn cancel_property_side_request(
    State(state): State<SideRequestState>,
    actor: Actor,
    path: RequestPath,
) -> Result<Json<PropertySideRequestResponse>, UseCaseError> {
    close(&state, &actor, path, Closing::Cancel).await
}

async fn close(
    state: &SideRequestState,
    actor: &Actor,
    path: RequestPath,
    closing: Closing,
) -> Result<Json<PropertySideRequestResponse>, UseCaseError> {
    let (property_id, id) = ids(path)?;
    let request = CloseSideRequestRequest {
        property_id,
        id,
        closing,
    };
    let response = state.close.handle(actor, request).await?;
    Ok(Json(response.data.into()))
}
