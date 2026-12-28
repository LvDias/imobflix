pub(super) mod dto;
#[cfg(test)]
pub(super) mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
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
use super::authorization::dto::date;
use super::owner::owner_repository;
use super::property::dto::PropertyPageQuery;
use super::property::{desk, page, property_id};
use crate::application::repositories::traits::RentalMonthRepository;
use crate::application::usecases::property::{MANAGE, READ, WRITE, require_documents};
use crate::application::usecases::rental::RentalDesk;
use crate::application::usecases::rental::adjust::{AdjustRentalRequest, AdjustRentalUseCase};
use crate::application::usecases::rental::change_end::{
    ChangeRentalEndRequest, ChangeRentalEndUseCase,
};
use crate::application::usecases::rental::correct::CorrectRentalUseCase;
use crate::application::usecases::rental::dismiss_renewal::{
    DismissRentalRenewalRequest, DismissRentalRenewalUseCase,
};
use crate::application::usecases::rental::end::{EndRentalRequest, EndRentalUseCase};
use crate::application::usecases::rental::get_situation::{
    GetRentalSituationRequest, GetRentalSituationUseCase,
};
use crate::application::usecases::rental::list::{ListRentalsRequest, ListRentalsUseCase};
use crate::application::usecases::rental::list_changes::{
    ListRentalChangesRequest, ListRentalChangesUseCase,
};
use crate::application::usecases::rental::list_notices::{
    ListRentalNoticesRequest, ListRentalNoticesUseCase,
};
use crate::application::usecases::rental::list_of_contact::{
    ListRentalsOfContactRequest, ListRentalsOfContactUseCase,
};
use crate::application::usecases::rental::preview_penalty::{
    PreviewRentalPenaltyRequest, PreviewRentalPenaltyUseCase,
};
use crate::application::usecases::rental::register::{
    RegisterRentalRequest, RegisterRentalUseCase,
};
use crate::application::usecases::rental::remove::{RemoveRentalRequest, RemoveRentalUseCase};
use crate::application::usecases::rental::undo_adjustment::{
    UndoRentalAdjustmentRequest, UndoRentalAdjustmentUseCase,
};
use crate::application::usecases::rental::undo_ending::{
    UndoRentalEndingRequest, UndoRentalEndingUseCase,
};
use crate::context::PropertiesContext;
use crate::infra::database::{PostgresRentalMonthRepository, PostgresRentalRepository};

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

#[derive(Clone)]
struct RentalRoutes {
    list: Arc<ListRentalsUseCase>,
    register: Arc<RegisterRentalUseCase>,
    get_situation: Arc<GetRentalSituationUseCase>,
    correct: Arc<CorrectRentalUseCase>,
    remove: Arc<RemoveRentalUseCase>,
    list_changes: Arc<ListRentalChangesUseCase>,
    adjust: Arc<AdjustRentalUseCase>,
    undo_adjustment: Arc<UndoRentalAdjustmentUseCase>,
    change_end: Arc<ChangeRentalEndUseCase>,
    preview_penalty: Arc<PreviewRentalPenaltyUseCase>,
    end: Arc<EndRentalUseCase>,
    undo_ending: Arc<UndoRentalEndingUseCase>,
    dismiss_renewal: Arc<DismissRentalRenewalUseCase>,
    list_notices: Arc<ListRentalNoticesUseCase>,
    list_of_contact: Arc<ListRentalsOfContactUseCase>,
}

pub fn rental_desk(context: &PropertiesContext) -> RentalDesk {
    RentalDesk {
        property_desk: desk(context),
        rental_repository: Arc::new(PostgresRentalRepository::new(
            context.write_door(),
            context.owner_lock.clone(),
        )),
        owner_repository: owner_repository(context),
        owner_directory: context.owners.clone(),
        transfer_shares_enabled: context.transfer_shares_enabled,
    }
}

pub fn month_repository(context: &PropertiesContext) -> Arc<dyn RentalMonthRepository> {
    Arc::new(PostgresRentalMonthRepository::new(context.pool.clone()))
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = rental_desk(context);
    let state = RentalRoutes {
        list: Arc::new(ListRentalsUseCase::new(desk.clone())),
        register: Arc::new(RegisterRentalUseCase::new(desk.clone())),
        get_situation: Arc::new(GetRentalSituationUseCase::new(desk.clone())),
        correct: Arc::new(CorrectRentalUseCase::new(
            desk.clone(),
            month_repository(context),
        )),
        remove: Arc::new(RemoveRentalUseCase::new(
            desk.clone(),
            context.storage.clone(),
        )),
        list_changes: Arc::new(ListRentalChangesUseCase::new(desk.clone())),
        adjust: Arc::new(AdjustRentalUseCase::new(desk.clone())),
        undo_adjustment: Arc::new(UndoRentalAdjustmentUseCase::new(desk.clone())),
        change_end: Arc::new(ChangeRentalEndUseCase::new(desk.clone())),
        preview_penalty: Arc::new(PreviewRentalPenaltyUseCase::new(desk.clone())),
        end: Arc::new(EndRentalUseCase::new(desk.clone())),
        undo_ending: Arc::new(UndoRentalEndingUseCase::new(desk.clone())),
        dismiss_renewal: Arc::new(DismissRentalRenewalUseCase::new(desk.clone())),
        list_notices: Arc::new(ListRentalNoticesUseCase::new(desk.clone())),
        list_of_contact: Arc::new(ListRentalsOfContactUseCase::new(desk)),
    };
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
        .with_state(state)
}

pub fn rental_ids(
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<(Uuid, Uuid), UseCaseError> {
    ids.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("property rental"))
}

pub fn may_change(actor: &Actor) -> Result<(), UseCaseError> {
    require_documents(actor)?;
    actor.require(WRITE)
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals",
    tag = "property rental",
    operation_id = "listPropertyRentals",
    params(("id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The one in force first, and then the last to start", body = PropertyRentalListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rentals(
    State(state): State<RentalRoutes>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalListResponse>, UseCaseError> {
    require_documents(&actor)?;
    let request = ListRentalsRequest {
        property_id: property_id(id)?,
        page: page(query)?,
    };
    Ok(Json(state.list.handle(&actor, request).await?.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: it already has a rental in force, was removed, is only for sale, or lost the data of its owner. conflict: the property changed after the page was read. In an agency also refused when who was sent by a reference cannot enter now, and conflict when the captor or what the person may do changed meanwhile", body = ErrorBody),
        (status = 422, description = "The name of the field of terms, fee, fee_base, transfer_day or rent_receiver. landlord_shares also when they are turned off, or in an agency. landlord_ids also when somebody is no longer an owner, and the lists of people when a customer is not available any more, or when there is an open request to erase their data, and then only an owner or an admin who did not bring the customer adds them. In the own property of a broker, also a customer that they did not bring, with the message to show", body = ErrorBody),
    )
)]
async fn register_property_rental(
    State(state): State<RentalRoutes>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RegisterPropertyRentalQuery>, QueryRejection>,
    body: Result<Json<RegisterPropertyRentalBody>, JsonRejection>,
) -> Result<(StatusCode, Json<PropertyRentalResponse>), UseCaseError> {
    may_change(&actor)?;
    let property_id = property_id(id)?;
    let Query(query) = query?;
    let Json(body) = body?;
    let request = RegisterRentalRequest {
        property_id,
        property_version: body.property_version,
        action_id: query.action_id,
        terms: body.terms.terms()?,
    };
    let registered = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(registered.data.into())))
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
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
    )
)]
async fn get_property_rental_situation(
    State(state): State<RentalRoutes>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PropertyRentalSituationResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = GetRentalSituationRequest {
        property_id: property_id(id)?,
    };
    let found = state.get_situation.handle(&actor, request).await?;
    Ok(Json(found.data.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: somebody of the rental was anonymized, and then it does not change any more, not even without them, or the property was removed or lost the data of its owner", body = ErrorBody),
        (status = 422, description = "The fields of the registration, ended_on, confirms_new_ended_on, condominium_fee_payer, property_tax_payer or amounts_from. Who is already in the rental may stay after leaving the property, and who the person does not see cannot be taken out", body = ErrorBody),
    )
)]
async fn correct_property_rental(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<CorrectPropertyRentalBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let Json(body) = body?;
    let request = body.into_request((property_id, id))?;
    let corrected = state.correct.handle(&actor, request).await?;
    Ok(Json(corrected.data.into()))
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
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused, with the message to show: its months have payments not removed", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn remove_property_rental(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    require_documents(&actor)?;
    actor.require(MANAGE)?;
    let (property_id, id) = rental_ids(ids)?;
    let Query(query) = query?;
    let request = RemoveRentalRequest {
        property_id,
        id,
        version: query.version,
    };
    state.remove.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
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
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rental_changes(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalChangeListResponse>, UseCaseError> {
    require_documents(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let request = ListRentalChangesRequest {
        property_id,
        id,
        page: page(query)?,
    };
    Ok(Json(
        state.list_changes.handle(&actor, request).await?.into(),
    ))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read, or from_rent_cents is not the rent any more. refused: the rental ended, or is a vacation", body = ErrorBody),
        (status = 422, description = "Field percentage, agreed_rent_cents, starts_on, next_adjustment_on, confirms_lower_rent or confirms_early_adjustment, the one that is missing", body = ErrorBody),
    )
)]
async fn adjust_property_rental(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<AdjustPropertyRentalBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let Json(body) = body?;
    let request = AdjustRentalRequest {
        property_id,
        id,
        version: body.version,
        form: body.form()?,
    };
    let adjusted = state.adjust.handle(&actor, request).await?;
    Ok(Json(adjusted.data.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: it is not the last one, or the rental ended", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn undo_property_rental_adjustment(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    let Path((property_id, id, adjustment_id)) =
        ids.map_err(|_| UseCaseError::NotFound("property rental"))?;
    let Query(query) = query?;
    let request = UndoRentalAdjustmentRequest {
        property_id,
        id,
        adjustment_id,
        version: query.version,
    };
    let undone = state.undo_adjustment.handle(&actor, request).await?;
    Ok(Json(undone.data.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: the rental ended, or its end is more than 60 days away", body = ErrorBody),
        (status = 422, description = "Field ends_on", body = ErrorBody),
    )
)]
async fn change_property_rental_end(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<ChangePropertyRentalEndBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let Json(body) = body?;
    let request = ChangeRentalEndRequest {
        property_id,
        id,
        version: body.version,
        ends_on: body.new_end()?,
    };
    let changed = state.change_end.handle(&actor, request).await?;
    Ok(Json(changed.data.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "refused: the rental ended", body = ErrorBody),
        (status = 422, description = "Field ended_on or agreed_penalty_cents", body = ErrorBody),
    )
)]
async fn preview_property_rental_penalty(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<PreviewPropertyRentalPenaltyBody>, JsonRejection>,
) -> Result<Json<PropertyRentalPenaltyResponse>, UseCaseError> {
    may_change(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let Json(body) = body?;
    let request = PreviewRentalPenaltyRequest {
        property_id,
        id,
        ended_on: date("ended_on", &body.ended_on)?,
        agreed_penalty_cents: body.agreed_penalty_cents,
    };
    let preview = state.preview_penalty.handle(&actor, request).await?;
    Ok(Json(preview.data.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused: it had already ended", body = ErrorBody),
        (status = 422, description = "Field ended_on, reason or agreed_penalty_cents", body = ErrorBody),
    )
)]
async fn end_property_rental(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<EndPropertyRentalBody>, JsonRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let Json(body) = body?;
    let request = EndRentalRequest {
        property_id,
        id,
        version: body.version,
        form: body.form()?,
    };
    let ended = state.end.handle(&actor, request).await?;
    Ok(Json(ended.data.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused, with the message to show: another rental was registered, the property is not for rent any more or was removed, somebody of the rental was, or a landlord does not own the property any more", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn undo_property_rental_ending(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalResponse>, UseCaseError> {
    may_change(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let Query(query) = query?;
    let request = UndoRentalEndingRequest {
        property_id,
        id,
        version: query.version,
    };
    let undone = state.undo_ending.handle(&actor, request).await?;
    Ok(Json(undone.data.into()))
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
        (status = 403, description = "Without property:write or customer:document, not the web channel, or a property of the agency of which the person only sees the overview", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read", body = ErrorBody),
        (status = 422, description = "Field version", body = ErrorBody),
    )
)]
async fn dismiss_property_rental_renewal(
    State(state): State<RentalRoutes>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalVersionQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    may_change(&actor)?;
    let (property_id, id) = rental_ids(ids)?;
    let Query(query) = query?;
    let request = DismissRentalRenewalRequest {
        property_id,
        id,
        version: query.version,
    };
    state.dismiss_renewal.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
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
        (status = 404, description = "Properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rental_notices(
    State(state): State<RentalRoutes>,
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalNoticeListResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = ListRentalNoticesRequest { page: page(query)? };
    Ok(Json(
        state.list_notices.handle(&actor, request).await?.into(),
    ))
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
        (status = 404, description = "The customer is not in this workspace or was removed; or properties are turned off, or the account is an agency and they are turned off for it", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_rentals_of_contact(
    State(state): State<RentalRoutes>,
    actor: Actor,
    contact_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<ContactRentalListResponse>, UseCaseError> {
    require_documents(&actor)?;
    let Path(contact_id) = contact_id.map_err(|_| UseCaseError::NotFound("contact"))?;
    let page = page(query)?;
    let request = ListRentalsOfContactRequest { contact_id, page };
    let listed = state.list_of_contact.handle(&actor, request).await?;
    Ok(Json(ContactRentalListResponse::new(listed, contact_id)))
}
