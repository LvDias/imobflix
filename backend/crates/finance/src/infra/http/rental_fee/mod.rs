mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    AnswerRentalFeeBody, ConfirmRentalFeeBody, ListRentalFeesQuery, RentalFeeListResponse,
    RentalFeeResponse,
};
use super::commission::dto::ConfirmCommissionErrorBody;
use crate::application::ports::RentalFeeDirectory;
use crate::application::usecases::rental_fee::answer::{
    AnswerRentalFeeRequest, AnswerRentalFeeUseCase,
};
use crate::application::usecases::rental_fee::confirm::{
    ConfirmRentalFeeResponse, ConfirmRentalFeeUseCase,
};
use crate::application::usecases::rental_fee::list::ListRentalFeesUseCase;
use crate::context::FinanceContext;

#[derive(OpenApi)]
#[openapi(paths(list_rental_fees, confirm_rental_fee, answer_rental_fee))]
pub struct ApiDoc;

#[derive(Clone)]
struct RentalFeeState {
    answer: Arc<AnswerRentalFeeUseCase>,
    confirm: Arc<ConfirmRentalFeeUseCase>,
    list: Arc<ListRentalFeesUseCase>,
}

pub fn router(context: &FinanceContext, rentals: Arc<dyn RentalFeeDirectory>) -> Router {
    let desk = context.rental_fee_desk(rentals);
    let state = RentalFeeState {
        answer: Arc::new(AnswerRentalFeeUseCase::new(desk.clone())),
        confirm: Arc::new(ConfirmRentalFeeUseCase::new(desk.clone())),
        list: Arc::new(ListRentalFeesUseCase::new(desk)),
    };
    Router::new()
        .route("/finance/rental-fees", get(list_rental_fees))
        .route(
            "/finance/rental-fees/{id}/confirmation",
            post(confirm_rental_fee),
        )
        .route("/finance/rental-fees/{id}/review", put(answer_rental_fee))
        .route_layer(middleware::from_fn(hide_from_agencies))
        .with_state(state)
}

/// An agency has no months of rentals.
async fn hide_from_agencies(
    actor: Actor,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    if actor.agency_member_id().is_some() {
        return Err(UseCaseError::NotFound("route"));
    }
    Ok(next.run(request).await)
}

fn id(path: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    path.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("rental fee"))
}

#[utoipa::path(
    get,
    path = "/finance/rental-fees",
    tag = "finance",
    operation_id = "listRentalFees",
    params(ListRentalFeesQuery),
    responses(
        (status = 200, description = "One view, newest first. counts is always of the two views that wait for a person. What went to a book this person cannot open is not here nor in any count", body = RentalFeeListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open. The owner without one still sees what waits", body = ErrorBody),
        (status = 404, description = "The reviews are off, or the account is an agency", body = ErrorBody),
        (status = 422, description = "Unknown view or invalid page", body = ErrorBody),
    )
)]
async fn list_rental_fees(
    State(state): State<RentalFeeState>,
    actor: Actor,
    query: Result<Query<ListRentalFeesQuery>, QueryRejection>,
) -> Result<Json<RentalFeeListResponse>, UseCaseError> {
    let Query(query) = query?;
    let response = state.list.handle(&actor, query.request()?).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/finance/rental-fees/{id}/confirmation",
    tag = "finance",
    operation_id = "confirmRentalFee",
    params(("id" = Uuid, Path)),
    request_body = ConfirmRentalFeeBody,
    responses(
        (status = 200, description = "The fee is now one settled income of the book. The same person repeating it creates nothing and gets the review as it is", body = RentalFeeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "A book or a review this person cannot open, the reviews are off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "Nothing was saved. refused: already reviewed, worth nothing any more, or another fee of the same rental was confirmed with an amount that is not the one of now. conflict: the fee is another one by now, or the book or the category was removed. similar_income: the chosen book already has an income with this amount, up to 10 days from date, or 60 for the brokerage, that is of no other rental fee nor transfer; or a removed record of the same rental, month and kind was resolved with its entry still in a book, whatever its amount, day and book. One income at a time: send the id of the last one", body = ConfirmCommissionErrorBody),
        (status = 422, description = "Nothing was saved. Fields book, category, account, amount or date", body = ErrorBody),
    )
)]
async fn confirm_rental_fee(
    State(state): State<RentalFeeState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ConfirmRentalFeeBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let id = id(path)?;
    let Json(body) = body?;
    let request = body.request(id, clock::now())?;
    Ok(match state.confirm.handle(&actor, request).await? {
        ConfirmRentalFeeResponse::Confirmed(details) => {
            Json(RentalFeeResponse::from(*details)).into_response()
        }
        ConfirmRentalFeeResponse::SimilarIncome(similar) => {
            let body = ConfirmCommissionErrorBody::asking(
                similar,
                "Já existe uma receita parecida no livro. \
                 Confira se é o dinheiro desta taxa antes de confirmar.",
            );
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
    })
}

#[utoipa::path(
    put,
    path = "/finance/rental-fees/{id}/review",
    tag = "finance",
    operation_id = "answerRentalFee",
    params(("id" = Uuid, Path)),
    request_body = AnswerRentalFeeBody,
    responses(
        (status = 200, description = "The answer is saved, and no entry changes. The same answer again changes nothing", body = RentalFeeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or no company book this person can open", body = ErrorBody),
        (status = 404, description = "Not a review this person can open, the reviews are off, or the account is an agency", body = ErrorBody),
        (status = 409, description = "Nothing was saved. refused: it is in another state. conflict: the fee is another one by now", body = ErrorBody),
        (status = 422, description = "amount is missing, or is not of this answer", body = ErrorBody),
    )
)]
async fn answer_rental_fee(
    State(state): State<RentalFeeState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<AnswerRentalFeeBody>, JsonRejection>,
) -> Result<Json<RentalFeeResponse>, UseCaseError> {
    let id = id(path)?;
    let Json(body) = body?;
    let request = AnswerRentalFeeRequest {
        id,
        answer: body.answer()?,
        now: clock::now(),
    };
    Ok(Json(state.answer.handle(&actor, request).await?.into()))
}
