mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    PairEntriesBody, RegisterMissingSideBody, RegisterPersonalMoneyBody, RegisterTransferBody,
    TransferResponse, TransferVersionQuery, UpdateTransferBody,
};
use crate::application::usecases::transfer::TransferDesk;
use crate::application::usecases::transfer::get::{GetTransferRequest, GetTransferUseCase};
use crate::application::usecases::transfer::pair::PairEntriesUseCase;
use crate::application::usecases::transfer::register::RegisterTransferUseCase;
use crate::application::usecases::transfer::register_missing_side::RegisterMissingSideUseCase;
use crate::application::usecases::transfer::register_personal_money::RegisterPersonalMoneyUseCase;
use crate::application::usecases::transfer::remove::{
    RemoveTransferRequest, RemoveTransferUseCase,
};
use crate::application::usecases::transfer::unpair::{
    UnpairTransferRequest, UnpairTransferUseCase,
};
use crate::application::usecases::transfer::update::UpdateTransferUseCase;
use crate::context::FinanceContext;

#[derive(OpenApi)]
#[openapi(paths(
    register_transfer,
    register_personal_money,
    get_transfer,
    update_transfer,
    remove_transfer,
    unpair_transfer,
    pair_entries,
    register_missing_side
))]
pub struct ApiDoc;

#[derive(Clone)]
struct TransferState {
    get: Arc<GetTransferUseCase>,
    pair: Arc<PairEntriesUseCase>,
    register: Arc<RegisterTransferUseCase>,
    register_missing_side: Arc<RegisterMissingSideUseCase>,
    register_personal_money: Arc<RegisterPersonalMoneyUseCase>,
    remove: Arc<RemoveTransferUseCase>,
    unpair: Arc<UnpairTransferUseCase>,
    update: Arc<UpdateTransferUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let desk = TransferDesk::new(
        context.book_access(),
        context.entry_repository(),
        context.transfer_repository(),
    );
    let state = TransferState {
        get: Arc::new(GetTransferUseCase::new(desk.clone())),
        pair: Arc::new(PairEntriesUseCase::new(desk.clone())),
        register: Arc::new(RegisterTransferUseCase::new(desk.clone())),
        register_missing_side: Arc::new(RegisterMissingSideUseCase::new(desk.clone())),
        register_personal_money: Arc::new(RegisterPersonalMoneyUseCase::new(desk.clone())),
        remove: Arc::new(RemoveTransferUseCase::new(desk.clone())),
        unpair: Arc::new(UnpairTransferUseCase::new(desk.clone())),
        update: Arc::new(UpdateTransferUseCase::new(desk)),
    };
    Router::new()
        .route("/finance/transfers", post(register_transfer))
        .route(
            "/finance/transfers/{id}",
            get(get_transfer)
                .put(update_transfer)
                .delete(remove_transfer),
        )
        .route("/finance/transfers/{id}/pair", delete(unpair_transfer))
        .route(
            "/finance/personal-money-expenses",
            post(register_personal_money),
        )
        .route("/finance/pairs", post(pair_entries))
        .route("/finance/missing-sides", post(register_missing_side))
        .with_state(state)
}

fn transfer_id(path: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    path.map(|Path(id)| id)
        .map_err(|_| UseCaseError::NotFound("transfer"))
}

#[utoipa::path(
    post,
    path = "/finance/transfers",
    tag = "finance",
    operation_id = "registerTransfer",
    request_body = RegisterTransferBody,
    responses(
        (status = 201, description = "One entry in each book. The client makes action_id; repeating it gives the same transfer and creates nothing", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open, or the transfer of this action_id was removed", body = ErrorBody),
        (status = 409, description = "Something chosen was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, the same book twice (field book), or a category of a group its side does not take", body = ErrorBody),
    )
)]
async fn register_transfer(
    State(state): State<TransferState>,
    actor: Actor,
    body: Result<Json<RegisterTransferBody>, JsonRejection>,
) -> Result<(StatusCode, Json<TransferResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state.register.handle(&actor, body.try_into()?).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    post,
    path = "/finance/personal-money-expenses",
    tag = "finance",
    operation_id = "registerPersonalMoneyExpense",
    request_body = RegisterPersonalMoneyBody,
    responses(
        (status = 201, description = "An expense and a contribution in the book of the company and, with sender, the expense in the personal book. The client makes action_id; repeating it creates nothing", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open, or what this action_id created was removed", body = ErrorBody),
        (status = 409, description = "Something chosen was removed meanwhile", body = ErrorBody),
        (status = 422, description = "Invalid field, a book of the wrong kind, or a category of a group its side does not take", body = ErrorBody),
    )
)]
async fn register_personal_money(
    State(state): State<TransferState>,
    actor: Actor,
    body: Result<Json<RegisterPersonalMoneyBody>, JsonRejection>,
) -> Result<(StatusCode, Json<TransferResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state
        .register_personal_money
        .handle(&actor, body.try_into()?)
        .await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    get,
    path = "/finance/transfers/{id}",
    tag = "finance",
    operation_id = "getTransfer",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or one of its books is closed to this person", body = ErrorBody),
        (status = 404, description = "No such transfer in a book this person can open", body = ErrorBody),
    )
)]
async fn get_transfer(
    State(state): State<TransferState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<TransferResponse>, UseCaseError> {
    let id = transfer_id(path)?;
    let response = state.get.handle(&actor, GetTransferRequest { id }).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/finance/transfers/{id}",
    tag = "finance",
    operation_id = "updateTransfer",
    params(("id" = Uuid, Path)),
    request_body = UpdateTransferBody,
    responses(
        (status = 200, description = "Every entry saved together", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or one of its books is closed to this person", body = ErrorBody),
        (status = 404, description = "No such transfer in a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed it first. refused: a charge, a loan or a paid invoice controls one of the sides", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn update_transfer(
    State(state): State<TransferState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateTransferBody>, JsonRejection>,
) -> Result<Json<TransferResponse>, UseCaseError> {
    let id = transfer_id(path)?;
    let Json(body) = body?;
    let response = state.update.handle(&actor, body.request(id)?).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/finance/transfers/{id}",
    tag = "finance",
    operation_id = "removeTransfer",
    params(("id" = Uuid, Path), TransferVersionQuery),
    responses(
        (status = 200, description = "Every entry removed; what was removed", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or one of its books is closed to this person", body = ErrorBody),
        (status = 404, description = "No such transfer in a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed it first. refused: a charge, a loan or a paid invoice controls one of the sides", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn remove_transfer(
    State(state): State<TransferState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TransferVersionQuery>, QueryRejection>,
) -> Result<Json<TransferResponse>, UseCaseError> {
    let id = transfer_id(path)?;
    let Query(query) = query?;
    let version = query.version;
    let response = state
        .remove
        .handle(&actor, RemoveTransferRequest { id, version })
        .await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/finance/transfers/{id}/pair",
    tag = "finance",
    operation_id = "unpairTransfer",
    params(("id" = Uuid, Path), TransferVersionQuery),
    responses(
        (status = 200, description = "The entries stay, each in its book, without a link between the books; the transfer as it was. An expense paid with personal money stays linked to its contribution", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or one of its books is closed to this person", body = ErrorBody),
        (status = 404, description = "No such transfer in a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else changed it first. refused: it has no pair in another book", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn unpair_transfer(
    State(state): State<TransferState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TransferVersionQuery>, QueryRejection>,
) -> Result<Json<TransferResponse>, UseCaseError> {
    let id = transfer_id(path)?;
    let Query(query) = query?;
    let version = query.version;
    let response = state
        .unpair
        .handle(&actor, UnpairTransferRequest { id, version })
        .await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/pairs",
    tag = "finance",
    operation_id = "pairEntries",
    request_body = PairEntriesBody,
    responses(
        (status = 201, description = "The two entries are one transfer now. No total changes, and each keeps its date and status until someone edits the transfer", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an entry of a book this person can open", body = ErrorBody),
        (status = 409, description = "refused: one of them already has a pair or is cancelled. conflict: someone else changed it first", body = ErrorBody),
        (status = 422, description = "Different amounts (field amount), the same book (field book), or groups that do not go together (field category)", body = ErrorBody),
    )
)]
async fn pair_entries(
    State(state): State<TransferState>,
    actor: Actor,
    body: Result<Json<PairEntriesBody>, JsonRejection>,
) -> Result<(StatusCode, Json<TransferResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state.pair.handle(&actor, body.into()).await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    post,
    path = "/finance/missing-sides",
    tag = "finance",
    operation_id = "registerMissingSide",
    request_body = RegisterMissingSideBody,
    responses(
        (status = 201, description = "The entry created and linked. The client makes action_id; repeating it creates nothing", body = TransferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an entry or a book this person can open, or what this action_id created was removed", body = ErrorBody),
        (status = 409, description = "refused: the entry already has a pair or is cancelled. conflict: someone else changed it first", body = ErrorBody),
        (status = 422, description = "Invalid field, or a category of a group its side does not take", body = ErrorBody),
    )
)]
async fn register_missing_side(
    State(state): State<TransferState>,
    actor: Actor,
    body: Result<Json<RegisterMissingSideBody>, JsonRejection>,
) -> Result<(StatusCode, Json<TransferResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state
        .register_missing_side
        .handle(&actor, body.into())
        .await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}
