mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{PropertyOwnersResponse, SetPropertyOwnersBody};
use super::property::dto::{PropertyListResponse, PropertyPageQuery};
use super::property::{desk, page, property_id, with_covers};
use crate::application::repositories::traits::OwnerRepository;
use crate::application::usecases::owner::OwnerDesk;
use crate::application::usecases::owner::list::{
    ListPropertyOwnersRequest, ListPropertyOwnersUseCase,
};
use crate::application::usecases::owner::list_properties::{
    ListPropertiesOfOwnerRequest, ListPropertiesOfOwnerUseCase,
};
use crate::application::usecases::owner::set::{
    SetPropertyOwnersRequest, SetPropertyOwnersUseCase,
};
use crate::application::usecases::photo::list_covers::ListCoversUseCase;
use crate::context::PropertiesContext;
use crate::infra::database::PostgresOwnerRepository;

#[derive(OpenApi)]
#[openapi(paths(list_property_owners, set_property_owners, list_properties_of_owner))]
pub struct ApiDoc;

#[derive(Clone)]
struct OwnerState {
    list_covers: Arc<ListCoversUseCase>,
    list: Arc<ListPropertyOwnersUseCase>,
    set: Arc<SetPropertyOwnersUseCase>,
    list_properties: Arc<ListPropertiesOfOwnerUseCase>,
}

pub fn owner_repository(context: &PropertiesContext) -> Arc<dyn OwnerRepository> {
    let (door, lock) = (context.write_door(), context.owner_lock.clone());
    let referrals_enabled = context.referrals_enabled;
    Arc::new(PostgresOwnerRepository::new(door, lock, referrals_enabled))
}

pub fn router(context: &PropertiesContext, list_covers: Arc<ListCoversUseCase>) -> Router {
    let desk = OwnerDesk {
        property_desk: desk(context),
        owner_repository: owner_repository(context),
        owner_directory: context.owners.clone(),
    };
    Router::new()
        .route(
            "/properties/{id}/owners",
            get(list_property_owners).put(set_property_owners),
        )
        .route(
            "/properties/of-owner/{contact_id}",
            get(list_properties_of_owner),
        )
        .with_state(OwnerState {
            list_covers,
            list: Arc::new(ListPropertyOwnersUseCase::new(desk.clone())),
            set: Arc::new(SetPropertyOwnersUseCase::new(desk.clone())),
            list_properties: Arc::new(ListPropertiesOfOwnerUseCase::new(desk)),
        })
}

#[utoipa::path(
    get,
    path = "/properties/{id}/owners",
    tag = "property",
    operation_id = "listPropertyOwners",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "By name. Everything else about an owner is in the customer's record", body = PropertyOwnersResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn list_property_owners(
    State(state): State<OwnerState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyOwnersResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = ListPropertyOwnersRequest { id };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/properties/{id}/owners",
    tag = "property",
    operation_id = "setPropertyOwners",
    params(("id" = Uuid, Path)),
    request_body = SetPropertyOwnersBody,
    responses(
        (status = 200, description = "Saved, with the new version of the property", body = PropertyOwnersResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet; in an agency also a property of which the person only sees the overview, or the own one of another broker", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved the property first. refused, with the message to show: it takes out a landlord of the rental in force, which the message only says to who has customer:document", body = ErrorBody),
        (status = 422, description = "Field contact_ids: more than 10, repeated, or a customer that is not in this workspace or was removed. In the own property of a broker, also a customer that they did not bring, with the message to show", body = ErrorBody),
    )
)]
async fn set_property_owners(
    State(state): State<OwnerState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SetPropertyOwnersBody>, JsonRejection>,
) -> Result<Json<PropertyOwnersResponse>, UseCaseError> {
    let id = property_id(id)?;
    let Json(body) = body?;
    let request = SetPropertyOwnersRequest {
        id,
        version: body.version,
        contact_ids: body.contact_ids,
    };
    let response = state.set.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/properties/of-owner/{contact_id}",
    tag = "property",
    operation_id = "listPropertiesOfOwner",
    params(("contact_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "What this customer owns, in any status, the last changed first. Without the removed ones", body = PropertyListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The customer is not in this workspace or was removed; or properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_properties_of_owner(
    State(state): State<OwnerState>,
    actor: Actor,
    contact_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyListResponse>, UseCaseError> {
    let Path(contact_id) = contact_id.map_err(|_| UseCaseError::NotFound("contact"))?;
    let request = ListPropertiesOfOwnerRequest {
        contact_id,
        page: page(query)?,
    };
    let response = state.list_properties.handle(&actor, request).await?;
    let rows = with_covers(&state.list_covers, &actor, response.data).await?;
    Ok(Json(PropertyListResponse::new(rows, response.meta)))
}
