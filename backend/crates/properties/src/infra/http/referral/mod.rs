mod dto;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    PropertyReferralResponse, ReferredPropertyListResponse, RemovePropertyReferralBody,
    SavePropertyReferralBody, SetPropertyReferralValidityBody,
};
use super::property::dto::PropertyPageQuery;
use super::property::{desk, page, property_id};
use crate::application::usecases::referral::ReferralDesk;
use crate::application::usecases::referral::get::{
    GetPropertyReferralRequest, GetPropertyReferralUseCase,
};
use crate::application::usecases::referral::list_properties::{
    ListReferredPropertiesRequest, ListReferredPropertiesUseCase,
};
use crate::application::usecases::referral::remove::{
    RemovePropertyReferralRequest, RemovePropertyReferralUseCase,
};
use crate::application::usecases::referral::save::{
    SavePropertyReferralRequest, SavePropertyReferralUseCase,
};
use crate::application::usecases::referral::set_validity::{
    SetPropertyReferralValidityRequest, SetPropertyReferralValidityUseCase,
};
use crate::context::PropertiesContext;
use crate::infra::database::PostgresReferralRepository;

#[derive(OpenApi)]
#[openapi(paths(
    get_property_referral,
    save_property_referral,
    remove_property_referral,
    set_property_referral_validity,
    list_referred_properties
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ReferralState {
    get: Arc<GetPropertyReferralUseCase>,
    save: Arc<SavePropertyReferralUseCase>,
    remove: Arc<RemovePropertyReferralUseCase>,
    set_validity: Arc<SetPropertyReferralValidityUseCase>,
    list: Arc<ListReferredPropertiesUseCase>,
}

/// None of these exists while the referrals are off.
pub fn router(context: &PropertiesContext) -> Router {
    if !context.referrals_enabled {
        return Router::new();
    }
    let (door, lock) = (context.write_door(), context.owner_lock.clone());
    let desk = ReferralDesk {
        property_desk: desk(context),
        referral_repository: Arc::new(PostgresReferralRepository::new(door, lock)),
        owner_directory: context.owners.clone(),
    };
    Router::new()
        .route(
            "/properties/{id}/referral",
            get(get_property_referral).put(save_property_referral),
        )
        .route(
            "/properties/{id}/referral/remove",
            post(remove_property_referral),
        )
        .route(
            "/properties/{id}/referral/validity",
            put(set_property_referral_validity),
        )
        .route(
            "/properties/referred-by/{contact_id}",
            get(list_referred_properties),
        )
        .with_state(ReferralState {
            get: Arc::new(GetPropertyReferralUseCase::new(desk.clone())),
            save: Arc::new(SavePropertyReferralUseCase::new(desk.clone())),
            remove: Arc::new(RemovePropertyReferralUseCase::new(desk.clone())),
            set_validity: Arc::new(SetPropertyReferralValidityUseCase::new(desk.clone())),
            list: Arc::new(ListReferredPropertiesUseCase::new(desk)),
        })
}

#[utoipa::path(
    get,
    path = "/properties/{id}/referral",
    tag = "property",
    operation_id = "getPropertyReferral",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Who referred the property. data is null when nobody was recorded", body = PropertyReferralResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
    )
)]
async fn get_property_referral(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyReferralResponse>, UseCaseError> {
    let property_id = property_id(id)?;
    let request = GetPropertyReferralRequest { property_id };
    Ok(Json(state.get.handle(&actor, request).await?.into()))
}

#[utoipa::path(
    put,
    path = "/properties/{id}/referral",
    tag = "property",
    operation_id = "savePropertyReferral",
    params(("id" = Uuid, Path)),
    request_body = SavePropertyReferralBody,
    responses(
        (status = 204, description = "Records, changes who referred, or changes the note. The date is of the server, and a change keeps it. The version of the property stays the same"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet; in an agency also a property of which the person only sees the overview, or the own one of another broker", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
        (status = 409, description = "conflict: somebody saved it first; refused: the reader does not see who referred, the same whoever they are, or the property is leaving with its broker", body = ErrorBody),
        (status = 422, description = "Field referrer_id: a customer that this person does not see, or an owner of the property, with the message to show; reason: missing to change who referred", body = ErrorBody),
    )
)]
async fn save_property_referral(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SavePropertyReferralBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let property_id = property_id(id)?;
    let Json(body) = body?;
    let request = SavePropertyReferralRequest {
        property_id,
        referrer_id: body.referrer_id,
        note: body.note,
        version: body.version,
        reason: body.reason,
    };
    state.save.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/properties/{id}/referral/remove",
    tag = "property",
    operation_id = "removePropertyReferral",
    params(("id" = Uuid, Path)),
    request_body = RemovePropertyReferralBody,
    responses(
        (status = 204, description = "Removed. The history of the property keeps who and when, without a reason when who referred was anonymized"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet; in an agency also a property of which the person only sees the overview, or the own one of another broker", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
        (status = 409, description = "As in savePropertyReferral", body = ErrorBody),
        (status = 422, description = "Field reason: missing or too long", body = ErrorBody),
    )
)]
async fn remove_property_referral(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RemovePropertyReferralBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let property_id = property_id(id)?;
    let Json(body) = body?;
    let request = RemovePropertyReferralRequest {
        property_id,
        version: body.version,
        reason: body.reason,
    };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/properties/{id}/referral/validity",
    tag = "property",
    operation_id = "setPropertyReferralValidity",
    params(("id" = Uuid, Path)),
    request_body = SetPropertyReferralValidityBody,
    responses(
        (status = 204, description = "Marked as not valid, or valid again, which forgets the reason"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet; in an agency also a property of which the person only sees the overview, or the own one of another broker", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, or the referrals are off", body = ErrorBody),
        (status = 409, description = "As in savePropertyReferral", body = ErrorBody),
        (status = 422, description = "Field reason: missing or too long", body = ErrorBody),
    )
)]
async fn set_property_referral_validity(
    State(state): State<ReferralState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SetPropertyReferralValidityBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let property_id = property_id(id)?;
    let Json(body) = body?;
    let request = SetPropertyReferralValidityRequest {
        property_id,
        version: body.version,
        is_valid: body.is_valid,
        reason: body.reason,
    };
    state.set_validity.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/properties/referred-by/{contact_id}",
    tag = "property",
    operation_id = "listReferredProperties",
    params(("contact_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The properties that this customer referred and whose whole record the reader opens, the newest referral first", body = ReferredPropertyListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The customer is not in this workspace or was removed, or the referrals are off", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_referred_properties(
    State(state): State<ReferralState>,
    actor: Actor,
    contact_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<ReferredPropertyListResponse>, UseCaseError> {
    let Path(contact_id) = contact_id.map_err(|_| UseCaseError::NotFound("contact"))?;
    let request = ListReferredPropertiesRequest {
        contact_id,
        page: page(query)?,
    };
    Ok(Json(state.list.handle(&actor, request).await?.into()))
}
