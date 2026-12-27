pub mod dto;
#[cfg(test)]
mod tests;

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
    AddUnitBody, ListUnitsQuery, RenewReservationBody, ReservationNoticeListResponse,
    ReserveUnitBody, UnitHistoryListResponse, UnitListResponse, UnitResponse, UnitVersionBody,
    UpdateUnitBody, changed,
};
use super::development::dto::DevelopmentVersionQuery;
use super::development::found;
use super::property::dto::PropertyPageQuery;
use super::property::page;
use crate::application::usecases::property::{READ, WRITE};
use crate::application::usecases::unit::UnitDesk;
use crate::application::usecases::unit::add::AddUnitUseCase;
use crate::application::usecases::unit::change::{ChangeUnitRequest, ChangeUnitUseCase};
use crate::application::usecases::unit::get::{GetUnitRequest, GetUnitUseCase};
use crate::application::usecases::unit::list::ListUnitsUseCase;
use crate::application::usecases::unit::list_history::{
    ListUnitHistoryRequest, ListUnitHistoryUseCase,
};
use crate::application::usecases::unit::list_notices::{
    ListReservationNoticesRequest, ListReservationNoticesUseCase,
};
use crate::context::PropertiesContext;
use crate::enterprise::entities::UnitAction;
use crate::infra::database::PostgresUnitRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_units,
    add_unit,
    get_unit,
    update_unit,
    remove_unit,
    restore_unit,
    check_unit,
    reserve_unit,
    renew_unit_reservation,
    release_unit_reservation,
    sell_unit,
    undo_unit_sale,
    list_unit_history,
    list_reservation_notices
))]
pub struct ApiDoc;

#[derive(Clone)]
struct UnitState {
    list: Arc<ListUnitsUseCase>,
    add: Arc<AddUnitUseCase>,
    get: Arc<GetUnitUseCase>,
    change: Arc<ChangeUnitUseCase>,
    list_history: Arc<ListUnitHistoryUseCase>,
    list_notices: Arc<ListReservationNoticesUseCase>,
}

impl UnitState {
    async fn changed(
        &self,
        actor: &Actor,
        request: ChangeUnitRequest,
    ) -> Result<Json<UnitResponse>, UseCaseError> {
        let saved = self.change.handle(actor, request).await?.data;
        Ok(Json(UnitResponse { data: saved.into() }))
    }
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = UnitDesk {
        development_desk: super::development::desk(context),
        unit_repository: Arc::new(PostgresUnitRepository::new(
            context.pool.clone(),
            context.reserved_deals.clone(),
        )),
    };
    let state = UnitState {
        list: Arc::new(ListUnitsUseCase::new(desk.clone())),
        add: Arc::new(AddUnitUseCase::new(desk.clone())),
        get: Arc::new(GetUnitUseCase::new(desk.clone())),
        change: Arc::new(ChangeUnitUseCase::new(desk.clone())),
        list_history: Arc::new(ListUnitHistoryUseCase::new(desk.clone())),
        list_notices: Arc::new(ListReservationNoticesUseCase::new(desk)),
    };
    Router::new()
        .route(
            "/developments/reservation-notices",
            get(list_reservation_notices),
        )
        .route("/developments/{id}/units", get(list_units).post(add_unit))
        .route(
            "/developments/{id}/units/{unit_id}",
            get(get_unit).put(update_unit).delete(remove_unit),
        )
        .route(
            "/developments/{id}/units/{unit_id}/restoration",
            post(restore_unit),
        )
        .route("/developments/{id}/units/{unit_id}/check", put(check_unit))
        .route(
            "/developments/{id}/units/{unit_id}/reservation",
            post(reserve_unit)
                .put(renew_unit_reservation)
                .delete(release_unit_reservation),
        )
        .route(
            "/developments/{id}/units/{unit_id}/sale",
            put(sell_unit).delete(undo_unit_sale),
        )
        .route(
            "/developments/{id}/units/{unit_id}/history",
            get(list_unit_history),
        )
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/developments/{id}/units",
    tag = "unit",
    operation_id = "listUnits",
    params(("id" = Uuid, Path), ListUnitsQuery),
    responses(
        (status = 200, description = "The ones with a reservation first, by its end, and then by block and number. The removed ones only with removed=true", body = UnitListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_units(
    State(state): State<UnitState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListUnitsQuery>, QueryRejection>,
) -> Result<Json<UnitListResponse>, UseCaseError> {
    actor.require(READ)?;
    let id = found(id)?;
    let Query(query) = query?;
    let listed = state.list.handle(&actor, query.request(id)?).await?;
    Ok(Json(UnitListResponse::new(listed.data, listed.meta)))
}

#[utoipa::path(
    post,
    path = "/developments/{id}/units",
    tag = "unit",
    operation_id = "addUnit",
    params(("id" = Uuid, Path)),
    request_body = AddUnitBody,
    responses(
        (status = 201, description = "Added, available and checked today", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "The name of the field: missing, too long, a floor plan that is not of this development, or a block and number that another unit has", body = ErrorBody),
    )
)]
async fn add_unit(
    State(state): State<UnitState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AddUnitBody>, JsonRejection>,
) -> Result<(StatusCode, Json<UnitResponse>), UseCaseError> {
    actor.require(WRITE)?;
    let id = found(id)?;
    let Json(body) = body?;
    let added = state.add.handle(&actor, body.request(id)).await?.data;
    let added = UnitResponse { data: added.into() };
    Ok((StatusCode::CREATED, Json(added)))
}

#[utoipa::path(
    get,
    path = "/developments/{id}/units/{unit_id}",
    tag = "unit",
    operation_id = "getUnit",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path)),
    responses(
        (status = 200, description = "A removed one too, with is_removed", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn get_unit(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = GetUnitRequest { ids: found(ids)? };
    let unit = state.get.handle(&actor, request).await?.data;
    Ok(Json(UnitResponse { data: unit.into() }))
}

#[utoipa::path(
    put,
    path = "/developments/{id}/units/{unit_id}",
    tag = "unit",
    operation_id = "updateUnit",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path)),
    request_body = UpdateUnitBody,
    responses(
        (status = 200, description = "Saved. No deal changes", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first; refused: another floor plan, while an open deal has the unit", body = ErrorBody),
        (status = 422, description = "The name of the field: missing, too long, a floor plan that is not of this development, or a block and number that another unit has", body = ErrorBody),
    )
)]
async fn update_unit(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateUnitBody>, JsonRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Json(body) = body?;
    state.changed(&actor, body.request(ids)).await
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/units/{unit_id}",
    tag = "unit",
    operation_id = "removeUnit",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path), DevelopmentVersionQuery),
    responses(
        (status = 200, description = "Removed, and may be restored. The deals keep the text they have. version is the one of the unit", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, development registered by someone else, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first; refused: it is reserved", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_unit(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<DevelopmentVersionQuery>, QueryRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Query(DevelopmentVersionQuery { version }) = query?;
    let request = changed(ids, version, UnitAction::Remove);
    state.changed(&actor, request).await
}

#[utoipa::path(
    post,
    path = "/developments/{id}/units/{unit_id}/restoration",
    tag = "unit",
    operation_id = "restoreUnit",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path)),
    request_body = UnitVersionBody,
    responses(
        (status = 200, description = "Back in the development", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, development registered by someone else, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first", body = ErrorBody),
        (status = 422, description = "Its floor plan was removed, or another unit has its block and number", body = ErrorBody),
    )
)]
async fn restore_unit(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UnitVersionBody>, JsonRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Json(body) = body?;
    state
        .changed(&actor, changed(ids, body.version, UnitAction::Restore))
        .await
}

#[utoipa::path(
    put,
    path = "/developments/{id}/units/{unit_id}/check",
    tag = "unit",
    operation_id = "checkUnit",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path)),
    request_body = UnitVersionBody,
    responses(
        (status = 200, description = "Checked with the developer today", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn check_unit(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UnitVersionBody>, JsonRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Json(body) = body?;
    state
        .changed(&actor, changed(ids, body.version, UnitAction::Check))
        .await
}

#[utoipa::path(
    post,
    path = "/developments/{id}/units/{unit_id}/reservation",
    tag = "unit",
    operation_id = "reserveUnit",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path)),
    request_body = ReserveUnitBody,
    responses(
        (status = 200, description = "Reserved, or the answer of an earlier request with the same action_id. One that expired, or whose deal ended, is closed in the same write", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first; refused, with the message to show: it is reserved, it was sold, the deal of its reservation was closed, the deal is not open with this unit, or the deal still has a reservation of another unit", body = ErrorBody),
        (status = 422, description = "ends_at that is not in the future, or accepts_missing_registration when the development has no registration", body = ErrorBody),
    )
)]
async fn reserve_unit(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<ReserveUnitBody>, JsonRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Json(body) = body?;
    state.changed(&actor, body.request(ids)).await
}

#[utoipa::path(
    put,
    path = "/developments/{id}/units/{unit_id}/reservation",
    tag = "unit",
    operation_id = "renewUnitReservation",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path)),
    request_body = RenewReservationBody,
    responses(
        (status = 200, description = "With the new end. The history keeps both", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first; refused: there is no reservation, or its deal is not open any more", body = ErrorBody),
        (status = 422, description = "ends_at that is not in the future", body = ErrorBody),
    )
)]
async fn renew_unit_reservation(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<RenewReservationBody>, JsonRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Json(body) = body?;
    state.changed(&actor, body.request(ids)).await
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/units/{unit_id}/reservation",
    tag = "unit",
    operation_id = "releaseUnitReservation",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path), DevelopmentVersionQuery),
    responses(
        (status = 200, description = "Available again. version is the one of the unit", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first; refused: there is no reservation, or the person does not see its deal", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn release_unit_reservation(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<DevelopmentVersionQuery>, QueryRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Query(DevelopmentVersionQuery { version }) = query?;
    let request = changed(ids, version, UnitAction::Release);
    state.changed(&actor, request).await
}

#[utoipa::path(
    put,
    path = "/developments/{id}/units/{unit_id}/sale",
    tag = "unit",
    operation_id = "sellUnit",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path)),
    request_body = UnitVersionBody,
    responses(
        (status = 200, description = "Sold, by anybody. It closes a reservation that expired or whose deal ended", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first; refused: it is reserved for a deal that goes on", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn sell_unit(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UnitVersionBody>, JsonRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Json(body) = body?;
    state
        .changed(&actor, changed(ids, body.version, UnitAction::Sell))
        .await
}

#[utoipa::path(
    delete,
    path = "/developments/{id}/units/{unit_id}/sale",
    tag = "unit",
    operation_id = "undoUnitSale",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path), DevelopmentVersionQuery),
    responses(
        (status = 200, description = "Available again. version is the one of the unit", body = UnitResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed the unit first", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn undo_unit_sale(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<DevelopmentVersionQuery>, QueryRejection>,
) -> Result<Json<UnitResponse>, UseCaseError> {
    actor.require(WRITE)?;
    let ids = found(ids)?;
    let Query(DevelopmentVersionQuery { version }) = query?;
    let request = changed(ids, version, UnitAction::UndoSale);
    state.changed(&actor, request).await
}

#[utoipa::path(
    get,
    path = "/developments/{id}/units/{unit_id}/history",
    tag = "unit",
    operation_id = "listUnitHistory",
    params(("id" = Uuid, Path), ("unit_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The latest first", body = UnitHistoryListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid page", body = ErrorBody),
    )
)]
async fn list_unit_history(
    State(state): State<UnitState>,
    actor: Actor,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<UnitHistoryListResponse>, UseCaseError> {
    actor.require(READ)?;
    let request = ListUnitHistoryRequest {
        ids: found(ids)?,
        page: page(query)?,
    };
    let listed = state.list_history.handle(&actor, request).await?;
    let shown = UnitHistoryListResponse::new(listed.data, listed.meta);
    Ok(Json(shown))
}

#[utoipa::path(
    get,
    path = "/developments/reservation-notices",
    tag = "unit",
    operation_id = "listReservationNotices",
    params(PropertyPageQuery),
    responses(
        (status = 200, description = "The reservations that end in 24 hours, ended, or whose deal is not open any more, until somebody answers. By their end", body = ReservationNoticeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read, no workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, units are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid page", body = ErrorBody),
    )
)]
async fn list_reservation_notices(
    State(state): State<UnitState>,
    actor: Actor,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<ReservationNoticeListResponse>, UseCaseError> {
    actor.require(READ)?;
    let page = page(query)?;
    let request = ListReservationNoticesRequest { page };
    let listed = state.list_notices.handle(&actor, request).await?;
    let shown = ReservationNoticeListResponse::new(listed.data, listed.meta);
    Ok(Json(shown))
}
