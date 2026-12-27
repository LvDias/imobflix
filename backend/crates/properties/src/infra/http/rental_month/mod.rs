pub(super) mod dto;
#[cfg(test)]
mod tests;

use std::ops::RangeInclusive;
use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AccountRentalMonthListResponse, AccountRentalMonthSummaryQuery,
    AccountRentalMonthSummaryResponse, ChangePropertyRentalMonthAmountsBody,
    DismissPropertyRentalMonthBody, ListAccountRentalMonthsQuery,
    ListPropertyRentalMonthNoticesQuery, MonthIds, PropertyRentalMonthChangeListResponse,
    PropertyRentalMonthControlResponse, PropertyRentalMonthErrorBody,
    PropertyRentalMonthListResponse, PropertyRentalMonthMovesResponse, PropertyRentalMonthResponse,
    PropertyRentalMonthVersionsQuery, RecordPropertyRentalMonthBody,
    SetPropertyRentalMonthControlBody, UsePropertyRentalContractAmountsBody,
};
use super::property::dto::PropertyPageQuery;
use super::property::page;
use super::rental::dto::CorrectPropertyRentalBody;
use super::rental::{may_change, month_repository, rental_desk, rental_ids};
use crate::application::usecases::property::require_documents;
use crate::application::usecases::rental::preview_correction::PreviewRentalCorrectionUseCase;
use crate::application::usecases::rental_month::MonthDesk;
use crate::application::usecases::rental_month::change::{ChangeMonthRequest, ChangeMonthUseCase};
use crate::application::usecases::rental_month::get::{GetMonthRequest, GetMonthUseCase};
use crate::application::usecases::rental_month::get_control::{
    GetMonthControlRequest, GetMonthControlUseCase,
};
use crate::application::usecases::rental_month::list::{ListMonthsRequest, ListMonthsUseCase};
use crate::application::usecases::rental_month::list_changes::{
    ListMonthChangesRequest, ListMonthChangesUseCase,
};
use crate::application::usecases::rental_month::list_of_account::{
    ListAccountMonthsRequest, ListAccountMonthsUseCase,
};
use crate::application::usecases::rental_month::preview_control::PreviewMonthControlUseCase;
use crate::application::usecases::rental_month::set_control::SetMonthControlUseCase;
use crate::application::usecases::rental_month::sum_account::SumAccountMonthsUseCase;
use crate::context::PropertiesContext;
use crate::enterprise::entities::{MonthChange, RentalMonth};

#[derive(OpenApi)]
#[openapi(paths(
    get_property_rental_month_control,
    set_property_rental_month_control,
    preview_property_rental_month_control,
    preview_property_rental_correction,
    list_property_rental_months,
    get_property_rental_month,
    list_property_rental_month_changes,
    record_property_rental_month,
    remove_property_rental_month_record,
    change_property_rental_month_amounts,
    use_property_rental_contract_amounts,
    dismiss_property_rental_month,
    undo_property_rental_month_dismissal,
    list_account_rental_months,
    get_account_rental_month_summary,
    list_property_rental_month_notices
))]
pub struct ApiDoc;

#[derive(Clone)]
struct MonthRoutes {
    get_control: Arc<GetMonthControlUseCase>,
    set_control: Arc<SetMonthControlUseCase>,
    preview_control: Arc<PreviewMonthControlUseCase>,
    preview_correction: Arc<PreviewRentalCorrectionUseCase>,
    list: Arc<ListMonthsUseCase>,
    get: Arc<GetMonthUseCase>,
    change: Arc<ChangeMonthUseCase>,
    list_changes: Arc<ListMonthChangesUseCase>,
    list_of_account: Arc<ListAccountMonthsUseCase>,
    sum_account: Arc<SumAccountMonthsUseCase>,
}

impl MonthRoutes {
    /// The month after it, or why it was refused.
    async fn change(
        &self,
        actor: &Actor,
        request: ChangeMonthRequest,
    ) -> Result<Response, UseCaseError> {
        let again = GetMonthRequest {
            property_id: request.property_id,
            rental_id: request.rental_id,
            month: request.month,
        };
        if let Some(refusal) = self.change.handle(actor, request).await? {
            let body = PropertyRentalMonthErrorBody::from(refusal);
            return Ok((StatusCode::CONFLICT, Json(body)).into_response());
        }
        let view = self.get.handle(actor, again).await?;
        Ok(Json(PropertyRentalMonthResponse::from(view)).into_response())
    }
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = MonthDesk {
        rental_desk: rental_desk(context),
        month_repository: month_repository(context),
    };
    let state = MonthRoutes {
        get_control: Arc::new(GetMonthControlUseCase::new(desk.clone())),
        set_control: Arc::new(SetMonthControlUseCase::new(desk.clone())),
        preview_control: Arc::new(PreviewMonthControlUseCase::new(desk.clone())),
        preview_correction: Arc::new(PreviewRentalCorrectionUseCase::new(
            desk.rental_desk.clone(),
            desk.month_repository.clone(),
        )),
        list: Arc::new(ListMonthsUseCase::new(desk.clone())),
        get: Arc::new(GetMonthUseCase::new(desk.clone())),
        change: Arc::new(ChangeMonthUseCase::new(
            desk.clone(),
            context.rental_fees_enabled,
        )),
        list_changes: Arc::new(ListMonthChangesUseCase::new(desk.clone())),
        list_of_account: Arc::new(ListAccountMonthsUseCase::new(desk.clone())),
        sum_account: Arc::new(SumAccountMonthsUseCase::new(desk.month_repository)),
    };
    Router::new()
        .route(
            "/properties/{id}/rentals/{rental_id}/month-control",
            get(get_property_rental_month_control).put(set_property_rental_month_control),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/month-control-previews",
            post(preview_property_rental_month_control),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/correction-previews",
            post(preview_property_rental_correction),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months",
            get(list_property_rental_months),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months/{month}",
            get(get_property_rental_month),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months/{month}/changes",
            get(list_property_rental_month_changes),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months/{month}/records",
            post(record_property_rental_month),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months/{month}/records/{record_id}",
            delete(remove_property_rental_month_record),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months/{month}/amounts",
            put(change_property_rental_month_amounts),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months/{month}/contract-amounts",
            post(use_property_rental_contract_amounts),
        )
        .route(
            "/properties/{id}/rentals/{rental_id}/months/{month}/dismissal",
            post(dismiss_property_rental_month).delete(undo_property_rental_month_dismissal),
        )
        .route("/properties/rental-months", get(list_account_rental_months))
        .route(
            "/properties/rental-months/summary",
            get(get_account_rental_month_summary),
        )
        .route(
            "/properties/rental-month-notices",
            get(list_property_rental_month_notices),
        )
        .with_state(state)
}

fn no_month() -> UseCaseError {
    UseCaseError::NotFound("property rental month")
}

fn known_month(value: &str) -> Result<RentalMonth, UseCaseError> {
    RentalMonth::parse(value).ok_or_else(no_month)
}

fn month(ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>) -> Result<MonthIds, UseCaseError> {
    let Path((property_id, rental_id, value)) = ids.map_err(|_| no_month())?;
    Ok((property_id, rental_id, known_month(&value)?))
}

/// Far from both ends of the calendar, where a month has no neighbour.
const DUE_YEARS: RangeInclusive<i32> = 2000..=2100;

fn due_month(value: Option<String>) -> Result<Option<RentalMonth>, UseCaseError> {
    let parsed = |value: String| {
        RentalMonth::parse(&value)
            .filter(|month| DUE_YEARS.contains(&month.first_day().year()))
            .ok_or_else(|| UseCaseError::validation("due_month", "Informe um mês válido."))
    };
    value.map(parsed).transpose()
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals/{rental_id}/month-control",
    tag = "property rental month",
    operation_id = "getPropertyRentalMonthControl",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Turned on or not, the choices, and what may still change", body = PropertyRentalMonthControlResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn get_property_rental_month_control(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<PropertyRentalMonthControlResponse>, UseCaseError> {
    require_documents(&actor)?;
    let (property_id, rental_id) = rental_ids(ids)?;
    let request = GetMonthControlRequest {
        property_id,
        rental_id,
    };
    let view = state.get_control.handle(&actor, request).await?;
    Ok(Json(view.into()))
}

#[utoipa::path(
    put,
    path = "/properties/{id}/rentals/{rental_id}/month-control",
    tag = "property rental month",
    operation_id = "setPropertyRentalMonthControl",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = SetPropertyRentalMonthControlBody,
    responses(
        (status = 200, description = "Turned on, or adjusted. The months already stored keep their amounts", body = PropertyRentalMonthControlResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "has_records: charged_month does not change while the rental has a record. month_changed: the rental changed after the page was read. person_erased. Without a reason and with the message to show: the person does not manage the rental, or it is a vacation", body = PropertyRentalMonthErrorBody),
        (status = 422, description = "field is first_month: before the start, after the ending or the next month, more than 120 months before the current one, or after the oldest month already stored. The message says from which to which. condominium_fee or property_tax: missing with that amount in the contract, or sent without it. payers_from: not one of months_to_change_from", body = ErrorBody),
    )
)]
async fn set_property_rental_month_control(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<SetPropertyRentalMonthControlBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    may_change(&actor)?;
    let (property_id, rental_id) = rental_ids(ids)?;
    let Json(body) = body?;
    let request = body.into_request((property_id, rental_id))?;
    if let Some(refusal) = state.set_control.handle(&actor, request).await? {
        let body = PropertyRentalMonthErrorBody::from(refusal);
        return Ok((StatusCode::CONFLICT, Json(body)).into_response());
    }
    let request = GetMonthControlRequest {
        property_id,
        rental_id,
    };
    let view = state.get_control.handle(&actor, request).await?;
    Ok(Json(PropertyRentalMonthControlResponse::from(view)).into_response())
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/month-control-previews",
    tag = "property rental month",
    operation_id = "previewPropertyRentalMonthControl",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = SetPropertyRentalMonthControlBody,
    responses(
        (status = 200, description = "What the months without a record would change, without saving anything", body = PropertyRentalMonthMovesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused, with the message to show", body = ErrorBody),
        (status = 422, description = "The fields of the control", body = ErrorBody),
    )
)]
async fn preview_property_rental_month_control(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<SetPropertyRentalMonthControlBody>, JsonRejection>,
) -> Result<Json<PropertyRentalMonthMovesResponse>, UseCaseError> {
    may_change(&actor)?;
    let ids = rental_ids(ids)?;
    let Json(body) = body?;
    let moves = state
        .preview_control
        .handle(&actor, body.into_request(ids)?)
        .await?;
    Ok(Json(moves.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/correction-previews",
    tag = "property rental month",
    operation_id = "previewPropertyRentalCorrection",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path)),
    request_body = CorrectPropertyRentalBody,
    responses(
        (status = 200, description = "What the months without a record would change, without saving anything", body = PropertyRentalMonthMovesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "conflict: the rental changed after the page was read. refused, with the message to show", body = ErrorBody),
        (status = 422, description = "The fields of the correction", body = ErrorBody),
    )
)]
async fn preview_property_rental_correction(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<CorrectPropertyRentalBody>, JsonRejection>,
) -> Result<Json<PropertyRentalMonthMovesResponse>, UseCaseError> {
    may_change(&actor)?;
    let ids = rental_ids(ids)?;
    let Json(body) = body?;
    let moves = state
        .preview_correction
        .handle(&actor, body.into_request(ids)?)
        .await?;
    Ok(Json(moves.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals/{rental_id}/months",
    tag = "property rental month",
    operation_id = "listPropertyRentalMonths",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), PropertyPageQuery),
    responses(
        (status = 200, description = "The newest first, from the first month of the control to the next one or to the one of the ending. Empty while the control is off", body = PropertyRentalMonthListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rental_months(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalMonthListResponse>, UseCaseError> {
    require_documents(&actor)?;
    let (property_id, rental_id) = rental_ids(ids)?;
    let request = ListMonthsRequest {
        property_id,
        rental_id,
        page: page(query)?,
    };
    let listed = state.list.handle(&actor, request).await?;
    Ok(Json(listed.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}",
    tag = "property rental month",
    operation_id = "getPropertyRentalMonth",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01")),
    responses(
        (status = 200, description = "The whole month. One that the rental does not have is a 404", body = PropertyRentalMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
    )
)]
async fn get_property_rental_month(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
) -> Result<Json<PropertyRentalMonthResponse>, UseCaseError> {
    require_documents(&actor)?;
    let (property_id, rental_id, month) = month(ids)?;
    let request = GetMonthRequest {
        property_id,
        rental_id,
        month,
    };
    let view = state.get.handle(&actor, request).await?;
    Ok(Json(view.into()))
}

#[utoipa::path(
    get,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}/changes",
    tag = "property rental month",
    operation_id = "listPropertyRentalMonthChanges",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01"), PropertyPageQuery),
    responses(
        (status = 200, description = "The newest first. A removed record stays, without to whom it was", body = PropertyRentalMonthChangeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rental_month_changes(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    query: Result<Query<PropertyPageQuery>, QueryRejection>,
) -> Result<Json<PropertyRentalMonthChangeListResponse>, UseCaseError> {
    require_documents(&actor)?;
    let (property_id, rental_id, month) = month(ids)?;
    let request = ListMonthChangesRequest {
        property_id,
        rental_id,
        month,
        page: page(query)?,
    };
    let listed = state.list_changes.handle(&actor, request).await?;
    Ok(Json(listed.into()))
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}/records",
    tag = "property rental month",
    operation_id = "recordPropertyRentalMonth",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01")),
    request_body = RecordPropertyRentalMonthBody,
    responses(
        (status = 200, description = "Recorded, and the month after it. The first record of a month keeps its amounts", body = PropertyRentalMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "month_changed or person_erased. Without a reason and with the message to show: the month was dismissed, or the control is off", body = PropertyRentalMonthErrorBody),
        (status = 422, description = "field is on: missing or after today. amount_cents: zero, or above what the month takes, and for the brokerage above fits_cents. late_charges_cents: below zero, or zero with amount_cents at zero, which is what a paid month refuses. contact_id: not a landlord of the rental now. reason or fee_kind: brokerage, and the contract has none. kind: a kind that the way of the money of this month does not have. confirms_advance: above what there is to transfer; ask the person and send it again as true", body = ErrorBody),
    )
)]
async fn record_property_rental_month(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    body: Result<Json<RecordPropertyRentalMonthBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    may_change(&actor)?;
    let ids = month(ids)?;
    let Json(body) = body?;
    state.change(&actor, body.into_request(ids)?).await
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}/records/{record_id}",
    tag = "property rental month",
    operation_id = "removePropertyRentalMonthRecord",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01"), ("record_id" = Uuid, Path), PropertyRentalMonthVersionsQuery),
    responses(
        (status = 200, description = "Removed, and the month after it. The history keeps the day, the amount and who recorded it, and not to whom it was. Again: the month as it is", body = PropertyRentalMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "receipt_returned, with the message to show: part of this receipt was already returned to the tenant, and the return is removed first. month_changed. Never person_erased: a record leaves also after somebody was anonymized, or it would hold the rental forever", body = PropertyRentalMonthErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn remove_property_rental_month_record(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String, Uuid)>, PathRejection>,
    query: Result<Query<PropertyRentalMonthVersionsQuery>, QueryRejection>,
) -> Result<Response, UseCaseError> {
    may_change(&actor)?;
    let Path((property_id, rental_id, value, record_id)) = ids.map_err(|_| no_month())?;
    let ids = (property_id, rental_id, known_month(&value)?);
    let Query(versions) = query?;
    let request = versions.into_request(ids, MonthChange::Removal(record_id));
    state.change(&actor, request).await
}

#[utoipa::path(
    put,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}/amounts",
    tag = "property rental month",
    operation_id = "changePropertyRentalMonthAmounts",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01")),
    request_body = ChangePropertyRentalMonthAmountsBody,
    responses(
        (status = 200, description = "Changed only in this month. The history keeps the old and the new ones", body = PropertyRentalMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "month_changed or person_erased. Without a reason and with the message to show: the month was dismissed, or the control is off", body = PropertyRentalMonthErrorBody),
        (status = 422, description = "field is rent_cents: zero, which is dismissing the month. condominium_fee_cents or property_tax_cents: invalid, or not in this month. fee_cents: above the rent. confirms_excess: below what was already paid; ask the person and send it again as true", body = ErrorBody),
    )
)]
async fn change_property_rental_month_amounts(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    body: Result<Json<ChangePropertyRentalMonthAmountsBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    may_change(&actor)?;
    let ids = month(ids)?;
    let Json(body) = body?;
    state.change(&actor, body.into_request(ids)).await
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}/contract-amounts",
    tag = "property rental month",
    operation_id = "usePropertyRentalContractAmounts",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01")),
    request_body = UsePropertyRentalContractAmountsBody,
    responses(
        (status = 200, description = "The month has the amounts of the contract. Who receives and the due date stay", body = PropertyRentalMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "month_changed, also when the contract gives other amounts by now, or person_erased. Without a reason and with the message to show: the month is dismissed, or the months of this rental were not turned on", body = PropertyRentalMonthErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
    )
)]
async fn use_property_rental_contract_amounts(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    body: Result<Json<UsePropertyRentalContractAmountsBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    may_change(&actor)?;
    let ids = month(ids)?;
    let Json(body) = body?;
    state.change(&actor, body.into_request(ids)).await
}

#[utoipa::path(
    post,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}/dismissal",
    tag = "property rental month",
    operation_id = "dismissPropertyRentalMonth",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01")),
    request_body = DismissPropertyRentalMonthBody,
    responses(
        (status = 200, description = "Nothing is owed in it. One already dismissed: the month as it is", body = PropertyRentalMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "has_records: it has a record of any kind not removed. month_changed or person_erased", body = PropertyRentalMonthErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
    )
)]
async fn dismiss_property_rental_month(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    body: Result<Json<DismissPropertyRentalMonthBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    may_change(&actor)?;
    let ids = month(ids)?;
    let Json(body) = body?;
    state.change(&actor, body.into_request(ids)).await
}

#[utoipa::path(
    delete,
    path = "/properties/{id}/rentals/{rental_id}/months/{month}/dismissal",
    tag = "property rental month",
    operation_id = "undoPropertyRentalMonthDismissal",
    params(("id" = Uuid, Path), ("rental_id" = Uuid, Path), ("month" = String, Path, example = "2027-01"), PropertyRentalMonthVersionsQuery),
    responses(
        (status = 200, description = "It is owed again. One that is not dismissed: the month as it is", body = PropertyRentalMonthResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:write or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "month_changed or person_erased", body = PropertyRentalMonthErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn undo_property_rental_month_dismissal(
    actor: Actor,
    State(state): State<MonthRoutes>,
    ids: Result<Path<(Uuid, Uuid, String)>, PathRejection>,
    query: Result<Query<PropertyRentalMonthVersionsQuery>, QueryRejection>,
) -> Result<Response, UseCaseError> {
    may_change(&actor)?;
    let ids = month(ids)?;
    let Query(versions) = query?;
    let request = versions.into_request(ids, MonthChange::DismissalUndone);
    state.change(&actor, request).await
}

#[utoipa::path(
    get,
    path = "/properties/rental-months",
    tag = "property rental month",
    operation_id = "listAccountRentalMonths",
    params(ListAccountRentalMonthsQuery),
    responses(
        (status = 200, description = "The late ones first, and then by the due date", body = AccountRentalMonthListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "due_month, or an invalid query", body = ErrorBody),
    )
)]
async fn list_account_rental_months(
    actor: Actor,
    State(state): State<MonthRoutes>,
    query: Result<Query<ListAccountRentalMonthsQuery>, QueryRejection>,
) -> Result<Json<AccountRentalMonthListResponse>, UseCaseError> {
    require_documents(&actor)?;
    let Query(query) = query?;
    let request = ListAccountMonthsRequest {
        filter: query.filter.with(due_month(query.due_month)?),
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let listed = state.list_of_account.handle(&actor, request).await?;
    Ok(Json(listed.into()))
}

#[utoipa::path(
    get,
    path = "/properties/rental-months/summary",
    tag = "property rental month",
    operation_id = "getAccountRentalMonthSummary",
    params(AccountRentalMonthSummaryQuery),
    responses(
        (status = 200, description = "The sums of the account, and how many months each filter has", body = AccountRentalMonthSummaryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "due_month", body = ErrorBody),
    )
)]
async fn get_account_rental_month_summary(
    actor: Actor,
    State(state): State<MonthRoutes>,
    query: Result<Query<AccountRentalMonthSummaryQuery>, QueryRejection>,
) -> Result<Json<AccountRentalMonthSummaryResponse>, UseCaseError> {
    require_documents(&actor)?;
    let Query(query) = query?;
    let due_month = due_month(query.due_month)?;
    let summed = state.sum_account.handle(&actor, due_month).await?;
    Ok(Json(summed.into()))
}

#[utoipa::path(
    get,
    path = "/properties/rental-month-notices",
    tag = "property rental month",
    operation_id = "listPropertyRentalMonthNotices",
    params(ListPropertyRentalMonthNoticesQuery),
    responses(
        (status = 200, description = "What is late, or has to be transferred by now, the oldest first. Only of rentals that the person still manages", body = AccountRentalMonthListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Without property:read or customer:document, or not the web channel", body = ErrorBody),
        (status = 404, description = "Not found in this workspace, the months of the rentals are turned off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_property_rental_month_notices(
    actor: Actor,
    State(state): State<MonthRoutes>,
    query: Result<Query<ListPropertyRentalMonthNoticesQuery>, QueryRejection>,
) -> Result<Json<AccountRentalMonthListResponse>, UseCaseError> {
    require_documents(&actor)?;
    let Query(query) = query?;
    let request = ListAccountMonthsRequest {
        filter: query.kind.into(),
        page: PageRequest::new(query.page, query.per_page)?,
    };
    let listed = state.list_of_account.handle(&actor, request).await?;
    Ok(Json(listed.into()))
}
