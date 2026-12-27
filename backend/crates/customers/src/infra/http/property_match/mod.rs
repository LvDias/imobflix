pub mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ListMatchesQuery, MatchingContactListResponse, MatchingPropertyListResponse,
    PropertySearchResponse, SavePropertySearchBody,
};
use super::contact::contact_id;
use crate::application::usecases::property_match::get_search::{
    GetPropertySearchRequest, GetPropertySearchUseCase,
};
use crate::application::usecases::property_match::list_contacts::{
    ListMatchingContactsRequest, ListMatchingContactsUseCase,
};
use crate::application::usecases::property_match::list_properties::{
    ListMatchingPropertiesRequest, ListMatchingPropertiesUseCase,
};
use crate::application::usecases::property_match::save_search::{
    SavePropertySearchRequest, SavePropertySearchUseCase,
};
use crate::context::CustomersContext;
use crate::infra::database::PostgresPropertySearchRepository;

#[derive(OpenApi)]
#[openapi(paths(
    get_property_search,
    save_property_search,
    list_matching_properties,
    list_matching_contacts
))]
pub struct ApiDoc;

#[derive(Clone)]
struct PropertyMatchState {
    get_search: Arc<GetPropertySearchUseCase>,
    save_search: Arc<SavePropertySearchUseCase>,
    list_properties: Arc<ListMatchingPropertiesUseCase>,
    list_contacts: Arc<ListMatchingContactsUseCase>,
}

/// None of these exists while the match is off.
pub fn router(context: &CustomersContext) -> Router {
    if !context.property_match_enabled {
        return Router::new();
    }
    let searches = Arc::new(PostgresPropertySearchRepository::new(context.pool.clone()));
    let directory = context.property_directory.clone();
    Router::new()
        .route(
            "/contacts/{id}/property-search",
            get(get_property_search).put(save_property_search),
        )
        .route(
            "/contacts/{id}/matching-properties",
            get(list_matching_properties),
        )
        .route(
            "/properties/{id}/matching-contacts",
            get(list_matching_contacts),
        )
        .with_state(PropertyMatchState {
            get_search: Arc::new(GetPropertySearchUseCase::new(
                searches.clone(),
                directory.clone(),
            )),
            save_search: Arc::new(SavePropertySearchUseCase::new(
                searches.clone(),
                directory.clone(),
            )),
            list_properties: Arc::new(ListMatchingPropertiesUseCase::new(
                searches.clone(),
                directory.clone(),
            )),
            list_contacts: Arc::new(ListMatchingContactsUseCase::new(searches, directory)),
        })
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/property-search",
    tag = "contact",
    operation_id = "getPropertySearch",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What the customer looks for. data is null when nothing was ever recorded", body = PropertySearchResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the match with properties is off", body = ErrorBody),
    )
)]
async fn get_property_search(
    State(state): State<PropertyMatchState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertySearchResponse>, UseCaseError> {
    let contact_id = contact_id(id)?;
    let response = state
        .get_search
        .handle(&actor, GetPropertySearchRequest { contact_id })
        .await?;
    Ok(Json(PropertySearchResponse {
        data: response.data.map(Into::into),
    }))
}

#[utoipa::path(
    put,
    path = "/contacts/{id}/property-search",
    tag = "contact",
    operation_id = "savePropertySearch",
    params(("id" = Uuid, Path)),
    request_body = SavePropertySearchBody,
    responses(
        (status = 204, description = "Records, changes or empties what the customer looks for. What is already stored is accepted again, whatever the version"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the match with properties is off", body = ErrorBody),
        (status = 409, description = "conflict: somebody changed it first", body = ErrorBody),
        (status = 422, description = "Field purpose: a price without it; state or city: one without the other, or a district without a city; districts: more than 10; bedrooms_from; price_from_cents; price_to_cents: below the lowest", body = ErrorBody),
    )
)]
async fn save_property_search(
    State(state): State<PropertyMatchState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SavePropertySearchBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let contact_id = contact_id(id)?;
    let Json(body) = body?;
    let request = SavePropertySearchRequest {
        contact_id,
        search: body.search.into(),
        version: body.version,
    };
    state.save_search.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/contacts/{id}/matching-properties",
    tag = "contact",
    operation_id = "listMatchingProperties",
    params(("id" = Uuid, Path), ListMatchesQuery),
    responses(
        (status = 200, description = "The available properties that the reader sees and that satisfy every field filled in what the customer looks for, the last changed first. Empty with nothing filled", body = MatchingPropertyListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the match with properties is off", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_matching_properties(
    State(state): State<PropertyMatchState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListMatchesQuery>, QueryRejection>,
) -> Result<Json<MatchingPropertyListResponse>, UseCaseError> {
    let contact_id = contact_id(id)?;
    let Query(query) = query?;
    let request = ListMatchingPropertiesRequest {
        contact_id,
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = state.list_properties.handle(&actor, request).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/matching-contacts",
    tag = "contact",
    operation_id = "listMatchingContacts",
    params(("id" = Uuid, Path), ListMatchesQuery),
    responses(
        (status = 200, description = "The customers that the reader sees in the list of customers and whose search this property satisfies. meta.total counts only them", body = MatchingContactListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the match with properties is off", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_matching_contacts(
    State(state): State<PropertyMatchState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListMatchesQuery>, QueryRejection>,
) -> Result<Json<MatchingContactListResponse>, UseCaseError> {
    let Path(property_id) = id.map_err(|_| UseCaseError::NotFound("property"))?;
    let Query(query) = query?;
    let request = ListMatchingContactsRequest {
        property_id,
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let response = state.list_contacts.handle(&actor, request).await?;
    Ok(Json(response.into()))
}
