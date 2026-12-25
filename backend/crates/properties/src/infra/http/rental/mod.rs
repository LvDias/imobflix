// shortcut: only the contract, the rules come next and take this out
#[allow(dead_code)]
mod dto;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AdjustPropertyRentalBody, ChangePropertyRentalEndBody, ContactRentalListResponse,
    CorrectPropertyRentalBody, EndPropertyRentalBody, PreviewPropertyRentalPenaltyBody,
    PropertyRentalChangeListResponse, PropertyRentalListResponse, PropertyRentalNoticeListResponse,
    PropertyRentalPenaltyResponse, PropertyRentalResponse, PropertyRentalSituationResponse,
    PropertyRentalVersionQuery, RegisterPropertyRentalBody, RegisterPropertyRentalQuery,
};
use super::property::dto::PropertyPageQuery;
use super::property::{page, property_id};
use crate::application::usecases::property::{MANAGE, READ, WRITE, require_documents};

#[derive(OpenApi)]
#[openapi(paths(
    list_property_rentals,
    register_property_rental,
    get_property_rental_situation,
    correct_property_rental,
    remove_property_rental,
    list_property_rental_changes,
    adjust_property_rental,
    undo_property_rental_adjustment,
    change_property_rental_end,
    preview_property_rental_penalty,
    end_property_rental,
    undo_property_rental_ending,
    dismiss_property_rental_renewal,
    list_property_rental_notices,
    list_rentals_of_contact
))]
pub struct ApiDoc;

pub fn router() -> Router {
    Router::new()
        .route(
            "/properties/{id}/rentals",
            get(list_property_rentals).post(register_property_rental),
        )
        .route(
            "/properties/{id}/rentals/situation",
            get(get_property_rental_situation),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}",
            put(correct_property_rental).delete(remove_property_rental),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/changes",
            get(list_property_rental_changes),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/adjustments",
            post(adjust_property_rental),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/adjustments/{adjustment_id}",
            delete(undo_property_rental_adjustment),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/end",
            put(change_property_rental_end),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/penalty-previews",
            post(preview_property_rental_penalty),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/ending",
            post(end_property_rental).delete(undo_property_rental_ending),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/renewal-dismissal",
            post(dismiss_property_rental_renewal),
        )
        .route(
            "/properties/rental-notices",
            get(list_property_rental_notices),
        )
        .route(
            "/properties/rentals-of/{contact_id}",
            get(list_rentals_of_contact),
        )
}

fn rental_ids(
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<(Uuid, Uuid), UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("property rental"))
}

fn may_change(actor: &Actor) -> Result<(), UseCaseError> {
    require_documents(actor)?;
    actor.require(WRITE)
}

/// Until the rules exist, nobody has a rental.
fn no_rental<T>() -> Result<T, UseCaseError> {
    Err(UseCaseError::NotFound("property rental"))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals",
    tag = "property rental",
    operation_id = "listPropertyRentals",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The last to start first, so the one in force is the first of page 1", body = PropertyRentalListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rentals(
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalListResponse>, UseCaseError> {
    require_documents(&actor)?;
    property_id(id)?;
    page(query)?;
    no_rental()
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals",
    tag = "property rental",
    operation_id = "registerPropertyRental",
    params(("id" = Uuid, Path), RegisterPropertyRentalQuery),
    request_body = RegisterPropertyRentalBody,
    responses(
        (status = 201, description = "Registered, and the property is rented, unless it was sold. Its asked rent does not change", body = PropertyRentalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: it already has a rental in force, was removed, is only for sale, or lost the data of its owner. conflict: the property changed after the page was read", body = ErrorBody),
        (status = 422, description = "The name of the field of terms, fee, fee_base, transfer_day or rent_receiver. landlord_ids also when somebody is no longer an owner, and the lists of people when a customer is not available any more", body = ErrorBody),
    )
)]
async fn register_property_rental(
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RegisterPropertyRentalQuery>, QueryRejection>,
    body: Result<Json<RegisterPropertyRentalBody>, JsonRejection>,
) -> Result<(StatusCode, Json<PropertyRentalResponse>), UseCaseError> {
    may_change(&actor)?;
    property_id(id)?;
    query?;
    body?;
    no_rental()
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals/situation",
    tag = "property rental",
    operation_id = "getPropertyRentalSituation",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "All that who only reads properties may know of the rentals", body = PropertyRentalSituationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn get_property_rental_situation(
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyRentalSituationResponse>, UseCaseError> {
    actor.require(READ)?;
    property_id(id)?;
    no_rental()
}

#[utoipa::path(
    put,
    path = "/properties/{id}/rentals/{rental_id}",
    tag = "property rental",
    operation_id = "correctPropertyRental",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = CorrectPropertyRentalBody,
    responses(
        (status = 200, description = "Corrected. The history keeps the names of the fields", body = PropertyRentalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: the property was removed or lost the data of its owner", body = ErrorBody),
        (status = 422, description = "The fields of the registration, ended_on or confirms_new_ended_on. Who is already in the rental may stay after leaving the property", body = ErrorBody),
    )
)]
async fn correct_property_rental(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<CorrectPropertyRentalBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    rental_ids(ids)?;
    body?;
    no_rental()
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/rentals/{rental_id}",
    tag = "property rental",
    operation_id = "removePropertyRental",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), PropertyRentalVersionQuery),
    responses(
        (status = 204, description = "For a rental registered by mistake: it, its history and its files are gone, with nothing to undo it, and it no longer holds its parties. The property is off the market if this one was in force, unless it was sold"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:manage or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn remove_property_rental(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    require_documents(&actor)?;
    actor.require(MANAGE)?;
    rental_ids(ids)?;
    query?;
    no_rental()
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals/{rental_id}/changes",
    tag = "property rental",
    operation_id = "listPropertyRentalChanges",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The newest first", body = PropertyRentalChangeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rental_changes(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalChangeListResponse>, UseCaseError> {
    require_documents(&actor)?;
    rental_ids(ids)?;
    page(query)?;
    no_rental()
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/adjustments",
    tag = "property rental",
    operation_id = "adjustPropertyRental",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = AdjustPropertyRentalBody,
    responses(
        (status = 200, description = "Adjusted. The rent asked in the property does not change", body = PropertyRentalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read, or from_rent_cents is not the rent any more. refused: the rental ended, or is a vacation", body = ErrorBody),
        (status = 422, description = "Field percentage, agreed_rent_cents, starts_on, next_adjustment_on, confirms_lower_rent or confirms_early_adjustment, the one that is missing", body = ErrorBody),
    )
)]
async fn adjust_property_rental(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<AdjustPropertyRentalBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    rental_ids(ids)?;
    body?;
    no_rental()
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/rentals/{rental_id}/adjustments/{adjustment_id}",
    tag = "property rental",
    operation_id = "undoPropertyRentalAdjustment",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("adjustment_id" = Uuid, Path), PropertyRentalVersionQuery),
    responses(
        (status = 200, description = "The rent and the date of the next adjustment are the ones before it. The history keeps both", body = PropertyRentalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: it is not the last one, or the rental ended", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn undo_property_rental_adjustment(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    ids.map_err(|_| UseCaseError::NotFound("property rental"))?;
    query?;
    no_rental()
}

#[utoipa::path(
    put,
    path = "/properties/{id}/rentals/{rental_id}/end",
    tag = "property rental",
    operation_id = "changePropertyRentalEnd",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = ChangePropertyRentalEndBody,
    responses(
        (status = 200, description = "Renewed, or going on without an end", body = PropertyRentalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: the rental ended, or its end is more than 60 days away", body = ErrorBody),
        (status = 422, description = "Field ends_on", body = ErrorBody),
    )
)]
async fn change_property_rental_end(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<ChangePropertyRentalEndBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    rental_ids(ids)?;
    body?;
    no_rental()
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/penalty-previews",
    tag = "property rental",
    operation_id = "previewPropertyRentalPenalty",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = PreviewPropertyRentalPenaltyBody,
    responses(
        (status = 200, description = "The penalty in proportion to the time left, with nothing saved, not even in the audit", body = PropertyRentalPenaltyResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "refused: the rental ended", body = ErrorBody),
        (status = 422, description = "Field ended_on or agreed_penalty_cents", body = ErrorBody),
    )
)]
async fn preview_property_rental_penalty(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<PreviewPropertyRentalPenaltyBody>, JsonRejection>,
) -> Result<Json<PropertyRentalPenaltyResponse>, UseCaseError> {
    may_change(&actor)?;
    rental_ids(ids)?;
    body?;
    no_rental()
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/ending",
    tag = "property rental",
    operation_id = "endPropertyRental",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = EndPropertyRentalBody,
    responses(
        (status = 200, description = "Ended, and the property is off the market, unless it was sold. Nothing goes to the finances", body = PropertyRentalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: it had already ended", body = ErrorBody),
        (status = 422, description = "Field ended_on, reason or agreed_penalty_cents", body = ErrorBody),
    )
)]
async fn end_property_rental(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<EndPropertyRentalBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    rental_ids(ids)?;
    body?;
    no_rental()
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/rentals/{rental_id}/ending",
    tag = "property rental",
    operation_id = "undoPropertyRentalEnding",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), PropertyRentalVersionQuery),
    responses(
        (status = 200, description = "In force again, and the property is rented, unless it was sold", body = PropertyRentalResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused, with the message to show: another rental was registered, the property is not for rent any more or was removed, or somebody of the rental was", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn undo_property_rental_ending(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    rental_ids(ids)?;
    query?;
    no_rental()
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/renewal-dismissal",
    tag = "property rental",
    operation_id = "dismissPropertyRentalRenewal",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), PropertyRentalVersionQuery),
    responses(
        (status = 204, description = "The notice of the renewal leaves for the whole account, until the end of the rental changes"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn dismiss_property_rental_renewal(
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    may_change(&actor)?;
    rental_ids(ids)?;
    query?;
    no_rental()
}

#[utoipa::path(
    get,
    path = "/properties/rental-notices",
    tag = "property rental",
    operation_id = "listPropertyRentalNotices",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "What comes up or has gone by, by date: adjustment and end of the guarantee from 30 days before, end of the rental from 60, and the renewal of a commercial one while it can be asked for. None of a rental that ended. Without customer:document only the ones of the end come", body = PropertyRentalNoticeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rental_notices(
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalNoticeListResponse>, UseCaseError> {
    actor.require(READ)?;
    page(query)?;
    no_rental()
}

#[utoipa::path(
    get,
    path = "/properties/rentals-of/{contact_id}",
    tag = "property rental",
    operation_id = "listRentalsOfContact",
    params(("contact_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "Where this customer is a landlord, a tenant or a guarantor, the last to start first", body = ContactRentalListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "The customer is not in this workspace or was removed; or properties are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_rentals_of_contact(
    actor: Actor,
    contact_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<ContactRentalListResponse>, UseCaseError> {
    require_documents(&actor)?;
    contact_id.map_err(|_| UseCaseError::NotFound("contact"))?;
    page(query)?;
    no_rental()
}
