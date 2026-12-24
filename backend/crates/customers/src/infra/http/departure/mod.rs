mod dto;

use std::sync::Arc;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    DepartureCustomerListResponse, DepartureCustomerResponse, DeparturePreviewQuery,
    DeparturePreviewResponse, ListDepartureCustomersQuery,
};
use super::contact::contact_id;
use crate::application::usecases::departure::customer::GetDepartureCustomerUseCase;
use crate::application::usecases::departure::customers::ListDepartureCustomersUseCase;
use crate::application::usecases::departure::preview::PreviewDepartureUseCase;
use crate::context::CustomersContext;
use crate::infra::database::PostgresDepartureRepository;

#[derive(OpenApi)]
#[openapi(paths(preview_departure, list_departure_customers, get_departure_customer))]
pub struct ApiDoc;

#[derive(Clone)]
struct DepartureState {
    preview: Arc<PreviewDepartureUseCase>,
    list: Arc<ListDepartureCustomersUseCase>,
    get: Arc<GetDepartureCustomerUseCase>,
}

pub fn router(context: &CustomersContext) -> Router {
    let departures = Arc::new(PostgresDepartureRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
    ));
    let members = &context.members;
    Router::new()
        .route("/departure-preview", get(preview_departure))
        .route(
            "/departure-preview/customers",
            get(list_departure_customers),
        )
        .route(
            "/departure-preview/customers/{id}",
            get(get_departure_customer),
        )
        .with_state(DepartureState {
            preview: Arc::new(PreviewDepartureUseCase::new(
                departures.clone(),
                members.clone(),
            )),
            list: Arc::new(ListDepartureCustomersUseCase::new(
                departures.clone(),
                members.clone(),
            )),
            get: Arc::new(GetDepartureCustomerUseCase::new(
                departures,
                members.clone(),
            )),
        })
}

#[utoipa::path(
    get,
    path = "/departure-preview",
    tag = "departure",
    operation_id = "previewDeparture",
    params(DeparturePreviewQuery),
    responses(
        (status = 200, description = "What would go, wait and stay if this person left the agency today. Changes nothing", body = DeparturePreviewResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an agency, about the owner, or about someone else without being owner or admin", body = ErrorBody),
        (status = 404, description = "Not an active member of this workspace", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn preview_departure(
    State(state): State<DepartureState>,
    actor: Actor,
    query: Result<Query<DeparturePreviewQuery>, QueryRejection>,
) -> Result<Json<DeparturePreviewResponse>, UseCaseError> {
    let Query(query) = query?;
    let response = state.preview.handle(&actor, query.member_id).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    get,
    path = "/departure-preview/customers",
    tag = "departure",
    operation_id = "listDepartureCustomers",
    params(ListDepartureCustomersQuery),
    responses(
        (status = 200, description = "By name, only about who asks. The held ones are in the preview", body = DepartureCustomerListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an agency, or the owner", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_departure_customers(
    State(state): State<DepartureState>,
    actor: Actor,
    query: Result<Query<ListDepartureCustomersQuery>, QueryRejection>,
) -> Result<Json<DepartureCustomerListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(&actor, query.group.into(), query.text.as_deref(), page)
        .await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    get,
    path = "/departure-preview/customers/{id}",
    tag = "departure",
    operation_id = "getDepartureCustomer",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What of this customer goes and what stays: names of fields and files, never a value", body = DepartureCustomerResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an agency, or the owner", body = ErrorBody),
        (status = 404, description = "Not a customer that who asks brought", body = ErrorBody),
    )
)]
async fn get_departure_customer(
    State(state): State<DepartureState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<DepartureCustomerResponse>, UseCaseError> {
    let response = state.get.handle(&actor, contact_id(id)?).await?;
    Ok(Json(response.into()))
}
