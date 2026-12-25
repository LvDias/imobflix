mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    RegistryNumberMatchesBody, RegistryNumberResponse, RevealedRegistryNumberResponse,
    SetRegistryNumberBody,
};
use super::property::dto::PropertyMatchListResponse;
use super::property::{desk, property_id};
use crate::application::usecases::registry_number::RegistryNumberDesk;
use crate::application::usecases::registry_number::get::{
    GetRegistryNumberRequest, GetRegistryNumberUseCase,
};
use crate::application::usecases::registry_number::list_matches::ListRegistryNumberMatchesUseCase;
use crate::application::usecases::registry_number::reveal::{
    RevealRegistryNumberRequest, RevealRegistryNumberUseCase,
};
use crate::application::usecases::registry_number::set::{
    SetRegistryNumberRequest, SetRegistryNumberUseCase,
};
use crate::context::PropertiesContext;
use crate::infra::database::PostgresRegistryNumberRepository;

#[derive(OpenApi)]
#[openapi(paths(
    get_property_registry_number,
    set_property_registry_number,
    reveal_property_registry_number,
    list_registry_number_matches
))]
pub struct ApiDoc;

#[derive(Clone)]
struct RegistryNumberState {
    get: Arc<GetRegistryNumberUseCase>,
    set: Arc<SetRegistryNumberUseCase>,
    reveal: Arc<RevealRegistryNumberUseCase>,
    list_matches: Arc<ListRegistryNumberMatchesUseCase>,
}

pub fn router(context: &PropertiesContext) -> Router {
    let (door, encryption) = (context.write_door(), context.encryption.clone());
    let desk = RegistryNumberDesk {
        property_desk: desk(context),
        registry_number_repository: Arc::new(PostgresRegistryNumberRepository::new(
            door, encryption,
        )),
    };
    let limit = context.reveal_limit.clone();
    Router::new()
        .route(
            "/properties/{id}/registry-number",
            get(get_property_registry_number).put(set_property_registry_number),
        )
        .route(
            "/properties/{id}/registry-number/reveals",
            post(reveal_property_registry_number),
        )
        .route(
            "/properties/matches/registry-number",
            post(list_registry_number_matches),
        )
        .with_state(RegistryNumberState {
            get: Arc::new(GetRegistryNumberUseCase::new(desk.clone())),
            set: Arc::new(SetRegistryNumberUseCase::new(desk.clone())),
            reveal: Arc::new(RevealRegistryNumberUseCase::new(desk.clone(), limit)),
            list_matches: Arc::new(ListRegistryNumberMatchesUseCase::new(desk)),
        })
}

#[utoipa::path(
    get,
    path = "/properties/{id}/registry-number",
    tag = "property",
    operation_id = "getPropertyRegistryNumber",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Masked; null when it was not informed", body = RegistryNumberResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn get_property_registry_number(
    State(state): State<RegistryNumberState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<RegistryNumberResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = GetRegistryNumberRequest { id };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/properties/{id}/registry-number",
    tag = "property",
    operation_id = "setPropertyRegistryNumber",
    params(("id" = Uuid, Path)),
    request_body = SetRegistryNumberBody,
    responses(
        (status = 200, description = "Saved, with the new version of the property", body = RegistryNumberResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, customer:document or property:write, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Someone else saved the property first. In an agency also conflict when the captor changed meanwhile, and refused, with the message to show, when what the person may do changed", body = ErrorBody),
        (status = 422, description = "Field registry_number: longer than 40 characters or without a digit", body = ErrorBody),
    )
)]
async fn set_property_registry_number(
    State(state): State<RegistryNumberState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SetRegistryNumberBody>, JsonRejection>,
) -> Result<Json<RegistryNumberResponse>, UseCaseError> {
    let id = property_id(id)?;
    let Json(body) = body?;
    let request = SetRegistryNumberRequest {
        id,
        version: body.version,
        registry_number: body.registry_number,
    };
    let response = state.set.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/registry-number/reveals",
    tag = "property",
    operation_id = "revealPropertyRegistryNumber",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Plain value; writes an audit record", body = RevealedRegistryNumberResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or without a registry number", body = ErrorBody),
        (status = 429, description = "More than 30 reveals in an hour, counted with the ones of customers", body = ErrorBody),
    )
)]
async fn reveal_property_registry_number(
    State(state): State<RegistryNumberState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<RevealedRegistryNumberResponse>, UseCaseError> {
    let id = property_id(id)?;
    let request = RevealRegistryNumberRequest { id };
    let response = state.reveal.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/properties/matches/registry-number",
    tag = "property",
    operation_id = "listRegistryNumberMatches",
    request_body = RegistryNumberMatchesBody,
    responses(
        (status = 200, description = "At most 5 properties with the same registry number, without the number. Saving is never refused by it", body = PropertyMatchListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Field registry_number: longer than 40 characters or without a digit", body = ErrorBody),
    )
)]
async fn list_registry_number_matches(
    State(state): State<RegistryNumberState>,
    actor: Actor,
    body: Result<Json<RegistryNumberMatchesBody>, JsonRejection>,
) -> Result<Json<PropertyMatchListResponse>, UseCaseError> {
    let Json(body) = body?;
    let response = state.list_matches.handle(&actor, body.into()).await?;
    Ok(Json(response.data.into()))
}
