mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, PageRequest, UseCaseError, clock};
use time::Date;
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ChargeListResponse, ChargeNoticeListResponse, ChargeResponse, ChargeWithPaymentsResponse,
    EndChargeBody, ListChargeNoticesQuery, PayChargeBody, RegisterChargeBody, SetChargeActiveBody,
    UpdateChargeBody,
};
use crate::application::usecases::charge::end::{EndChargeRequest, EndChargeUseCase};
use crate::application::usecases::charge::get::{GetChargeRequest, GetChargeUseCase};
use crate::application::usecases::charge::list::{ListChargesRequest, ListChargesUseCase};
use crate::application::usecases::charge::list_notices::{
    ListChargeNoticesRequest, ListChargeNoticesUseCase,
};
use crate::application::usecases::charge::pay::PayChargeUseCase;
use crate::application::usecases::charge::register::RegisterChargeUseCase;
use crate::application::usecases::charge::set_active::{
    SetChargeActiveRequest, SetChargeActiveUseCase,
};
use crate::application::usecases::charge::undo_payment::{
    UndoChargePaymentRequest, UndoChargePaymentUseCase,
};
use crate::application::usecases::charge::update::UpdateChargeUseCase;
use crate::context::FinanceContext;

#[derive(OpenApi)]
#[openapi(paths(
    list_charges,
    register_charge,
    get_charge,
    update_charge,
    set_charge_active,
    end_charge,
    pay_charge,
    undo_charge_payment,
    list_charge_notices
))]
pub struct ApiDoc;

#[derive(Clone)]
struct ChargeState {
    auto_charges_enabled: bool,
    end: Arc<EndChargeUseCase>,
    get: Arc<GetChargeUseCase>,
    list: Arc<ListChargesUseCase>,
    list_notices: Arc<ListChargeNoticesUseCase>,
    pay: Arc<PayChargeUseCase>,
    register: Arc<RegisterChargeUseCase>,
    set_active: Arc<SetChargeActiveUseCase>,
    undo_payment: Arc<UndoChargePaymentUseCase>,
    update: Arc<UpdateChargeUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let desk = context.charge_desk();
    let state = ChargeState {
        auto_charges_enabled: context.auto_charges_enabled,
        end: Arc::new(EndChargeUseCase::new(desk.clone())),
        get: Arc::new(GetChargeUseCase::new(desk.clone())),
        list: Arc::new(ListChargesUseCase::new(desk.clone())),
        list_notices: Arc::new(ListChargeNoticesUseCase::new(desk.clone())),
        pay: Arc::new(PayChargeUseCase::new(desk.clone())),
        register: Arc::new(RegisterChargeUseCase::new(desk.clone())),
        set_active: Arc::new(SetChargeActiveUseCase::new(desk.clone())),
        undo_payment: Arc::new(UndoChargePaymentUseCase::new(desk.clone())),
        update: Arc::new(UpdateChargeUseCase::new(desk)),
    };
    let charge = "/finance/books/{book_id}/charges/{id}";
    Router::new()
        .route("/finance/charge-notices", get(list_charge_notices))
        .route(
            "/finance/books/{book_id}/charges",
            get(list_charges).post(register_charge),
        )
        .route(charge, get(get_charge).put(update_charge))
        .route(&format!("{charge}/activation"), put(set_charge_active))
        .route(&format!("{charge}/end"), post(end_charge))
        .route(&format!("{charge}/payments"), post(pay_charge))
        .route(
            &format!("{charge}/payments/{{payment_id}}"),
            delete(undo_charge_payment),
        )
        .with_state(state)
}

impl ChargeState {
    fn ensure_may_mark(&self, enters_on_due: Option<bool>) -> Result<(), UseCaseError> {
        if enters_on_due == Some(true) && !self.auto_charges_enabled {
            return Err(UseCaseError::validation(
                "enters_on_due",
                "Lançar sozinha não está disponível.",
            ));
        }
        Ok(())
    }
}

fn today() -> Date {
    clock::business_date(clock::now())
}

fn ids<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("charge"))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/charges",
    tag = "finance",
    operation_id = "listCharges",
    params(("book_id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every charge of the book, the next due first and the ended ones last. totals.late has the active charges and totals.late_deactivated the others; ended ones are in neither. responsibles are the people who open the book", body = ChargeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
    )
)]
async fn list_charges(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ChargeListResponse>, UseCaseError> {
    let request = ListChargesRequest {
        book_id: ids(path)?,
        today: today(),
    };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(ChargeListResponse::new(response, actor.user_id())))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/charges",
    tag = "finance",
    operation_id = "registerCharge",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterChargeBody,
    responses(
        (status = 201, description = "The client makes action_id; repeating it gives the same charge and creates nothing", body = ChargeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
        (status = 409, description = "Something chosen was removed meanwhile, or the book already has 500 open charges (refused)", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn register_charge(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterChargeBody>, JsonRejection>,
) -> Result<(StatusCode, Json<ChargeResponse>), UseCaseError> {
    let book_id = ids(path)?;
    let Json(body) = body?;
    state.ensure_may_mark(body.enters_on_due)?;
    let request = body.request(book_id, today())?;
    let response = state.register.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/charges/{id}",
    tag = "finance",
    operation_id = "getCharge",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The charge and its last 5 payments, newest first", body = ChargeWithPaymentsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a charge of a book this person can open", body = ErrorBody),
    )
)]
async fn get_charge(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<ChargeWithPaymentsResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let request = GetChargeRequest {
        book_id,
        id,
        today: today(),
    };
    Ok(Json(state.get.handle(&actor, request).await?.into()))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/charges/{id}",
    tag = "finance",
    operation_id = "updateCharge",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateChargeBody,
    responses(
        (status = 200, description = "Saved. paid_until does not go behind a recorded payment. What entered by itself for a month no longer owed leaves the book", body = ChargeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a charge of a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused: the charge has ended", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn update_charge(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateChargeBody>, JsonRejection>,
) -> Result<Json<ChargeResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Json(body) = body?;
    state.ensure_may_mark(body.enters_on_due)?;
    let request = body.request(book_id, id, today())?;
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/charges/{id}/activation",
    tag = "finance",
    operation_id = "setChargeActive",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = SetChargeActiveBody,
    responses(
        (status = 200, description = "Deactivated or active again. Deactivated, it gives no notice and keeps adding late payments", body = ChargeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a charge of a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused: the charge has ended", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn set_charge_active(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<SetChargeActiveBody>, JsonRejection>,
) -> Result<Json<ChargeResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Json(body) = body?;
    let request = SetChargeActiveRequest {
        book_id,
        id,
        version: body.version,
        is_active: body.is_active,
        today: today(),
    };
    let response = state.set_active.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/charges/{id}/end",
    tag = "finance",
    operation_id = "endCharge",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = EndChargeBody,
    responses(
        (status = 200, description = "Ended today, for good. What entered by itself and nobody paid leaves the book", body = ChargeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a charge of a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused: the charge has ended", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn end_charge(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<EndChargeBody>, JsonRejection>,
) -> Result<Json<ChargeResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Json(body) = body?;
    let request = EndChargeRequest {
        book_id,
        id,
        version: body.version,
        today: today(),
    };
    let response = state.end.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/charges/{id}/payments",
    tag = "finance",
    operation_id = "payCharge",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = PayChargeBody,
    responses(
        (status = 201, description = "The expense was created, pending on a credit card and settled otherwise, and the charge moved to the next cycle. The one that entered by itself for this due date is settled, and no other is created. The same action_id again creates nothing and answers with the charge of now", body = ChargeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a charge of a book this person can open", body = ErrorBody),
        (status = 409, description = "refused: this cycle is already paid, the charge has ended, or its category, subcategory or card was removed. conflict: the charge changed, or this same payment was recorded and then undone, reload", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn pay_charge(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<PayChargeBody>, JsonRejection>,
) -> Result<(StatusCode, Json<ChargeResponse>), UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Json(body) = body?;
    let request = body.request(book_id, id, today())?;
    let response = state.pay.handle(&actor, request).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/charges/{id}/payments/{payment_id}",
    tag = "finance",
    operation_id = "undoChargePayment",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path), ("payment_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The expense was removed and the charge went back one cycle", body = ChargeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Already undone, or not a charge of a book this person can open", body = ErrorBody),
        (status = 409, description = "refused: not the last payment, the expense is in a paid invoice or paired with another book, or the due day or paid_until changed after it. conflict: reload", body = ErrorBody),
    )
)]
async fn undo_charge_payment(
    State(state): State<ChargeState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid, Uuid)>, PathRejection>,
) -> Result<Json<ChargeResponse>, UseCaseError> {
    let (book_id, id, payment_id) = ids(path)?;
    let request = UndoChargePaymentRequest {
        book_id,
        id,
        payment_id,
        today: today(),
    };
    let response = state.undo_payment.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/finance/charge-notices",
    tag = "finance",
    operation_id = "listChargeNotices",
    params(ListChargeNoticesQuery),
    responses(
        (status = 200, description = "Active charges with notices on that are due or late, the oldest first, from every book this person opens. meta.total is the count beside the menu item; books has the count of each book, zero included", body = ChargeNoticeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_charge_notices(
    State(state): State<ChargeState>,
    actor: Actor,
    query: Result<Query<ListChargeNoticesQuery>, QueryRejection>,
) -> Result<Json<ChargeNoticeListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListChargeNoticesRequest {
        today: today(),
        page: PageRequest::new(query.page, query.per_page)?,
    };
    Ok(Json(
        state.list_notices.handle(&actor, request).await?.into(),
    ))
}
