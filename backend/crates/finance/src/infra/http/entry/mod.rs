mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    EntriesResponse, EntryListResponse, EntryResponse, ListEntriesQuery, RegisterEntryBody,
    RemoveEntryQuery, SettleEntryBody, UpdateEntryBody,
};
use crate::application::usecases::entry::EntryDesk;
use crate::application::usecases::entry::get::{GetEntryRequest, GetEntryUseCase};
use crate::application::usecases::entry::list::ListEntriesUseCase;
use crate::application::usecases::entry::register::RegisterEntryUseCase;
use crate::application::usecases::entry::remove::{RemoveEntryRequest, RemoveEntryUseCase};
use crate::application::usecases::entry::settle::SettleEntryUseCase;
use crate::application::usecases::entry::update::UpdateEntryUseCase;
use crate::context::FinanceContext;
use crate::infra::database::{PostgresEntryListRepository, PostgresInvoiceRepository};

#[derive(OpenApi)]
#[openapi(paths(
    list_entries,
    register_entry,
    get_entry,
    update_entry,
    remove_entry,
    settle_entry
))]
pub struct ApiDoc;

#[derive(Clone)]
struct EntryState {
    get: Arc<GetEntryUseCase>,
    list: Arc<ListEntriesUseCase>,
    register: Arc<RegisterEntryUseCase>,
    remove: Arc<RemoveEntryUseCase>,
    settle: Arc<SettleEntryUseCase>,
    update: Arc<UpdateEntryUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let desk = EntryDesk::new(
        context.book_access(),
        context.entry_repository(),
        Arc::new(PostgresEntryListRepository::new(context.pool.clone())),
        Arc::new(PostgresInvoiceRepository::new(context.pool.clone())),
    );
    let state = EntryState {
        get: Arc::new(GetEntryUseCase::new(desk.clone())),
        list: Arc::new(ListEntriesUseCase::new(desk.clone())),
        register: Arc::new(RegisterEntryUseCase::new(desk.clone())),
        remove: Arc::new(RemoveEntryUseCase::new(desk.clone())),
        settle: Arc::new(SettleEntryUseCase::new(desk.clone())),
        update: Arc::new(UpdateEntryUseCase::new(desk)),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/entries",
            get(list_entries).post(register_entry),
        )
        .route(
            "/finance/books/{book_id}/entries/{id}",
            get(get_entry).put(update_entry).delete(remove_entry),
        )
        .route(
            "/finance/books/{book_id}/entries/{id}/settlement",
            post(settle_entry),
        )
        .with_state(state)
}

fn ids<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("entry"))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/entries",
    tag = "finance",
    operation_id = "listEntries",
    params(("book_id" = Uuid, Path), ListEntriesQuery),
    responses(
        (status = 200, description = "Newest first. group takes several, separated by commas; status=counted is settled and pending; year alone is the whole year and neither is every date; text looks at the description and the note; awaited_in is an account, and gives the installments of a commission still pending that a line of its statement may be, of that account or of none, without the ones linked to a transfer", body = EntryListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_entries(
    State(state): State<EntryState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListEntriesQuery>, QueryRejection>,
) -> Result<Json<EntryListResponse>, UseCaseError> {
    let book_id = ids(path)?;
    let Query(query) = query?;
    let response = state.list.handle(&actor, query.request(book_id)?).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/entries",
    tag = "finance",
    operation_id = "registerEntry",
    params(("book_id" = Uuid, Path)),
    request_body = RegisterEntryBody,
    responses(
        (status = 201, description = "The entry, or every installment by date. The client makes action_id; repeating it gives the same entries and creates nothing", body = EntriesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open, or an entry of this action_id is no longer in it", body = ErrorBody),
        (status = 409, description = "Something chosen was removed meanwhile, or the card changed", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn register_entry(
    State(state): State<EntryState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<RegisterEntryBody>, JsonRejection>,
) -> Result<(StatusCode, Json<EntriesResponse>), UseCaseError> {
    let book_id = ids(path)?;
    let Json(body) = body?;
    let response = state
        .register
        .handle(&actor, body.request(book_id)?)
        .await?;
    Ok((StatusCode::CREATED, Json(response.data.into())))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/entries/{id}",
    tag = "finance",
    operation_id = "getEntry",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = EntryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an entry of a book this person can open", body = ErrorBody),
    )
)]
async fn get_entry(
    State(state): State<EntryState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<EntryResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let request = GetEntryRequest { book_id, id };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    put,
    path = "/finance/books/{book_id}/entries/{id}",
    tag = "finance",
    operation_id = "updateEntry",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = UpdateEntryBody,
    responses(
        (status = 200, description = "Saved; an installment changes alone", body = EntryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or a transfer with a book this person cannot open", body = ErrorBody),
        (status = 404, description = "Not an entry of a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused: another action controls it, and only the category (of the same group), the subcategory and the note change here", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
    )
)]
async fn update_entry(
    State(state): State<EntryState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<UpdateEntryBody>, JsonRejection>,
) -> Result<Json<EntryResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Json(body) = body?;
    let response = state
        .update
        .handle(&actor, body.request(book_id, id)?)
        .await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    delete,
    path = "/finance/books/{book_id}/entries/{id}",
    tag = "finance",
    operation_id = "removeEntry",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path), RemoveEntryQuery),
    responses(
        (status = 200, description = "What was removed. scope=following is for an installment: of this one and the next ones, removes those still pending and not controlled by another action", body = EntriesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or a transfer with a book this person cannot open", body = ErrorBody),
        (status = 404, description = "Not an entry of a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: changed since version, the one the person was looking at. refused: another action controls it, or no installment is pending", body = ErrorBody),
        (status = 422, description = "Without version, or scope=following on an entry that is not an installment", body = ErrorBody),
    )
)]
async fn remove_entry(
    State(state): State<EntryState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    query: Result<Query<RemoveEntryQuery>, QueryRejection>,
) -> Result<Json<EntriesResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Query(query) = query?;
    let request = RemoveEntryRequest {
        book_id,
        id,
        version: query.version,
        scope: query.scope.into(),
    };
    let response = state.remove.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/entries/{id}/settlement",
    tag = "finance",
    operation_id = "settleEntry",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = SettleEntryBody,
    responses(
        (status = 200, description = "Settled on this date", body = EntryResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access, or a transfer with a book this person cannot open", body = ErrorBody),
        (status = 404, description = "Not an entry of a book this person can open", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused: not pending, or another action controls it", body = ErrorBody),
        (status = 422, description = "Invalid date, or a card entry, which only its invoice settles (field status)", body = ErrorBody),
    )
)]
async fn settle_entry(
    State(state): State<EntryState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<SettleEntryBody>, JsonRejection>,
) -> Result<Json<EntryResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Json(body) = body?;
    let response = state
        .settle
        .handle(&actor, body.request(book_id, id))
        .await?;
    Ok(Json(response.data.into()))
}
