pub(super) mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    CommissionListResponse, CommissionResponse, ConfirmCommissionBody, ConfirmCommissionErrorBody,
    ListCommissionsQuery, SaveCommissionPartnerBody, SettleCommissionPartnerBody,
};
use super::position::RemovePositionQuery;
use crate::application::usecases::commission::confirm::{
    ConfirmCommissionResponse, ConfirmCommissionUseCase,
};
use crate::application::usecases::commission::list::ListCommissionsUseCase;
use crate::application::usecases::commission::partner::{
    ChangePartnerRequest, ChangePartnerUseCase, PartnerStep,
};
use crate::application::usecases::commission::review::{
    ReviewCommissionRequest, ReviewCommissionUseCase, ReviewStep,
};
use crate::context::FinanceContext;

#[derive(OpenApi)]
#[openapi(paths(
    list_commissions,
    confirm_commission,
    discard_commission,
    restore_commission,
    resolve_commission,
    save_commission_partner,
    remove_commission_partner,
    settle_commission_partner,
    undo_commission_partner_settlement
))]
pub struct ApiDoc;

#[derive(Clone)]
struct CommissionState {
    confirm: Arc<ConfirmCommissionUseCase>,
    list: Arc<ListCommissionsUseCase>,
    partner: Arc<ChangePartnerUseCase>,
    review: Arc<ReviewCommissionUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let desk = context.commission_desk();
    let state = CommissionState {
        confirm: Arc::new(ConfirmCommissionUseCase::new(desk.clone())),
        list: Arc::new(ListCommissionsUseCase::new(desk.clone())),
        partner: Arc::new(ChangePartnerUseCase::new(desk.clone())),
        review: Arc::new(ReviewCommissionUseCase::new(desk)),
    };
    let commission = "/finance/commissions/{id}";
    Router::new()
        .route("/finance/commissions", get(list_commissions))
        .route(
            &format!("{commission}/confirmation"),
            post(confirm_commission),
        )
        .route(&format!("{commission}/discard"), post(discard_commission))
        .route(&format!("{commission}/restore"), post(restore_commission))
        .route(
            &format!("{commission}/resolution"),
            post(resolve_commission),
        )
        .route(
            &format!("{commission}/partner"),
            put(save_commission_partner).delete(remove_commission_partner),
        )
        .route(
            &format!("{commission}/partner/settlement"),
            post(settle_commission_partner).delete(undo_commission_partner_settlement),
        )
        .with_state(state)
}

fn id(path: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    path.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("commission"))
}

async fn review(
    state: &CommissionState,
    actor: &Actor,
    path: Result<Path<Uuid>, PathRejection>,
    step: ReviewStep,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    let request = ReviewCommissionRequest {
        id: id(path)?,
        step,
        now: clock::now(),
    };
    let response = state.review.handle(actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    get,
    path = "/finance/commissions",
    tag = "finance",
    operation_id = "listCommissions",
    params(ListCommissionsQuery),
    responses(
        (status = 200, description = "One view, newest first. confirmed also has the resolved issues; closed has the discarded and the ones closed by a reopening. counts is always of the two views that wait for a person. What went to a book this person cannot open is not here nor in any count", body = CommissionListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open. The owner without one still sees what waits", body = ErrorBody),
        (status = 422, description = "Unknown view or invalid page", body = ErrorBody),
    )
)]
async fn list_commissions(
    State(state): State<CommissionState>,
    actor: Actor,
    query: Result<Query<ListCommissionsQuery>, QueryRejection>,
) -> Result<Json<CommissionListResponse>, UseCaseError> {
    let Query(query) = query?;
    let response = state.list.handle(&actor, query.request()?).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/finance/commissions/{id}/confirmation",
    tag = "finance",
    operation_id = "confirmCommission",
    params(("id" = Uuid, Path)),
    request_body = ConfirmCommissionBody,
    responses(
        (status = 200, description = "Every installment is now a pending entry of the book. The same person repeating it creates nothing and gets the commission as it is", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "A book or a commission this person cannot open", body = ErrorBody),
        (status = 409, description = "Nothing was saved. refused: already reviewed, or the deal was reopened. conflict: it changed during the confirmation, or the book or the category was removed. similar_income: the chosen book already has an income with the amount of an installment, up to 60 days from it, that is of no commission nor transfer", body = ConfirmCommissionErrorBody),
        (status = 422, description = "Nothing was saved. Fields book, category, amount, date, installments, parts, parts[i].date, parts[i].amount, or accepts_difference when the parts do not add up to amount", body = ErrorBody),
    )
)]
async fn confirm_commission(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ConfirmCommissionBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let id = id(path)?;
    let Json(body) = body?;
    let request = body.request(id, clock::now())?;
    Ok(match state.confirm.handle(&actor, request).await? {
        ConfirmCommissionResponse::Confirmed(details) => {
            Json(CommissionResponse::from(*details)).into_response()
        }
        ConfirmCommissionResponse::SimilarIncome(similar) => {
            let body = ConfirmCommissionErrorBody::from(similar);
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
    })
}

#[utoipa::path(
    post,
    path = "/finance/commissions/{id}/discard",
    tag = "finance",
    operation_id = "discardCommission",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "It goes to closed and can be restored. The deal does not change", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a commission this person can open", body = ErrorBody),
        (status = 409, description = "It is no longer waiting for a review", body = ErrorBody),
    )
)]
async fn discard_commission(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    review(&state, &actor, path, ReviewStep::Discard).await
}

#[utoipa::path(
    post,
    path = "/finance/commissions/{id}/restore",
    tag = "finance",
    operation_id = "restoreCommission",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "A discarded commission waits for a review again", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a commission this person can open", body = ErrorBody),
        (status = 409, description = "It is not discarded, or the deal was reopened", body = ErrorBody),
    )
)]
async fn restore_commission(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    review(&state, &actor, path, ReviewStep::Restore).await
}

#[utoipa::path(
    post,
    path = "/finance/commissions/{id}/resolution",
    tag = "finance",
    operation_id = "resolveCommission",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The issue is over. The entries stay as they are", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a commission this person can open", body = ErrorBody),
        (status = 409, description = "It has no open issue", body = ErrorBody),
    )
)]
async fn resolve_commission(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    review(&state, &actor, path, ReviewStep::Resolve).await
}

async fn change_partner(
    state: &CommissionState,
    actor: &Actor,
    id: Uuid,
    version: i32,
    step: PartnerStep,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    let request = ChangePartnerRequest { id, version, step };
    let response = state.partner.handle(actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/finance/commissions/{id}/partner",
    tag = "finance",
    operation_id = "saveCommissionPartner",
    params(("id" = Uuid, Path)),
    request_body = SaveCommissionPartnerBody,
    responses(
        (status = 200, description = "The share is a pending expense of the same book. Repeating what is already saved changes nothing, whatever the version", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a commission this person can open", body = ErrorBody),
        (status = 409, description = "Nothing was saved. conflict: stale version. refused: the commission is not in a book, its deal was reopened, the share was already passed on, or its expense is paired with an entry of another book", body = ErrorBody),
        (status = 422, description = "Nothing was saved. Fields name, creci, creci_state, percentage, amount, category or date", body = ErrorBody),
    )
)]
async fn save_commission_partner(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SaveCommissionPartnerBody>, JsonRejection>,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    let id = id(path)?;
    let Json(body) = body?;
    let version = body.version;
    change_partner(&state, &actor, id, version, body.step()?).await
}

#[utoipa::path(
    delete,
    path = "/finance/commissions/{id}/partner",
    tag = "finance",
    operation_id = "removeCommissionPartner",
    params(("id" = Uuid, Path), RemovePositionQuery),
    responses(
        (status = 200, description = "The expense left the book and the data of the partner was erased. Repeating it changes nothing", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a commission this person can open", body = ErrorBody),
        (status = 409, description = "conflict: stale version. refused: the share was already passed on, or its expense is paired with an entry of another book", body = ErrorBody),
        (status = 422, description = "No version", body = ErrorBody),
    )
)]
async fn remove_commission_partner(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RemovePositionQuery>, QueryRejection>,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    let id = id(path)?;
    let Query(query) = query?;
    change_partner(&state, &actor, id, query.version, PartnerStep::Remove).await
}

#[utoipa::path(
    post,
    path = "/finance/commissions/{id}/partner/settlement",
    tag = "finance",
    operation_id = "settleCommissionPartner",
    params(("id" = Uuid, Path)),
    request_body = SettleCommissionPartnerBody,
    responses(
        (status = 200, description = "Recorded as passed on: the expense is settled on this date. Nothing is paid by the system", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a commission this person can open", body = ErrorBody),
        (status = 409, description = "conflict: stale version. refused: no partner, a reopened deal, or an expense paired with an entry of another book", body = ErrorBody),
        (status = 422, description = "Fields date or account", body = ErrorBody),
    )
)]
async fn settle_commission_partner(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SettleCommissionPartnerBody>, JsonRejection>,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    let id = id(path)?;
    let Json(body) = body?;
    change_partner(&state, &actor, id, body.version, body.step()).await
}

#[utoipa::path(
    delete,
    path = "/finance/commissions/{id}/partner/settlement",
    tag = "finance",
    operation_id = "undoCommissionPartnerSettlement",
    params(("id" = Uuid, Path), RemovePositionQuery),
    responses(
        (status = 200, description = "The expense waits again, on the planned day and without an account", body = CommissionResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a commission this person can open", body = ErrorBody),
        (status = 409, description = "conflict: stale version. refused: no partner, a reopened deal, or an expense paired with an entry of another book", body = ErrorBody),
        (status = 422, description = "No version", body = ErrorBody),
    )
)]
async fn undo_commission_partner_settlement(
    State(state): State<CommissionState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RemovePositionQuery>, QueryRejection>,
) -> Result<Json<CommissionResponse>, UseCaseError> {
    let id = id(path)?;
    let Query(query) = query?;
    change_partner(&state, &actor, id, query.version, PartnerStep::UndoPassing).await
}
