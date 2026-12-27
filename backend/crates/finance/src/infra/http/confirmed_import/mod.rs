mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ConfirmedImportDetailsResponse, ConfirmedImportListResponse, ConfirmedImportResponse,
    ListConfirmedImportsQuery,
};
use crate::application::usecases::statement_import::StatementImportDesk;
use crate::application::usecases::statement_import::get_confirmed::{
    GetConfirmedImportRequest, GetConfirmedImportUseCase,
};
use crate::application::usecases::statement_import::list_confirmed::ListConfirmedImportsUseCase;
use crate::application::usecases::statement_import::undo::{
    UndoStatementImportRequest, UndoStatementImportUseCase,
};
use crate::context::FinanceContext;
use crate::infra::database::{
    PostgresConfirmedImportRepository, PostgresEntryListRepository,
    PostgresStatementImportRepository,
};

#[derive(OpenApi)]
#[openapi(paths(list_confirmed_imports, get_confirmed_import, undo_statement_import))]
pub struct ApiDoc;

#[derive(Clone)]
struct ConfirmedImportState {
    get: Arc<GetConfirmedImportUseCase>,
    list: Arc<ListConfirmedImportsUseCase>,
    undo: Arc<UndoStatementImportUseCase>,
}

/// None of these exists while undoing an import is off.
pub fn router(context: &FinanceContext) -> Router {
    if !context.undo_import_enabled {
        return Router::new();
    }
    let desk = StatementImportDesk::new(
        context.book_access(),
        context.entry_repository(),
        Arc::new(PostgresEntryListRepository::new(context.pool.clone())),
        Arc::new(PostgresStatementImportRepository::new(context.pool.clone())),
    );
    let imports = Arc::new(PostgresConfirmedImportRepository::new(context.pool.clone()));
    let state = ConfirmedImportState {
        get: Arc::new(GetConfirmedImportUseCase::new(
            desk.clone(),
            imports.clone(),
        )),
        list: Arc::new(ListConfirmedImportsUseCase::new(
            desk.clone(),
            imports.clone(),
        )),
        undo: Arc::new(UndoStatementImportUseCase::new(desk, imports)),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/confirmed-imports",
            get(list_confirmed_imports),
        )
        .route(
            "/finance/books/{book_id}/confirmed-imports/{id}",
            get(get_confirmed_import),
        )
        .route(
            "/finance/books/{book_id}/confirmed-imports/{id}/undoing",
            post(undo_statement_import),
        )
        .with_state(state)
}

fn ids<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("statement import"))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/confirmed-imports",
    tag = "finance",
    operation_id = "listConfirmedImports",
    params(("book_id" = Uuid, Path), ListConfirmedImportsQuery),
    responses(
        (status = 200, description = "The statement imports that were confirmed, newest first. The ones from before they were kept are not here, and cannot be undone. The routes of confirmed-imports exist only with undo_import_enabled", body = ConfirmedImportListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_confirmed_imports(
    State(state): State<ConfirmedImportState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<ListConfirmedImportsQuery>, QueryRejection>,
) -> Result<Json<ConfirmedImportListResponse>, UseCaseError> {
    let book_id = ids(path)?;
    let Query(query) = query?;
    let response = state.list.handle(&actor, query.request(book_id)?).await?;
    Ok(Json(response.into()))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/confirmed-imports/{id}",
    tag = "finance",
    operation_id = "getConfirmedImport",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What undoing it would do now to each of its entries, at most 5.000, not paginated. items is empty once it was undone", body = ConfirmedImportDetailsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an import that was kept, or in a book this person cannot open", body = ErrorBody),
    )
)]
async fn get_confirmed_import(
    State(state): State<ConfirmedImportState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<ConfirmedImportDetailsResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let request = GetConfirmedImportRequest { book_id, id };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/confirmed-imports/{id}/undoing",
    tag = "finance",
    operation_id = "undoStatementImport",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "What it created is cancelled, what it only settled waits again as it was, and the same file can be imported again. Repeating it changes nothing and gives the same answer", body = ConfirmedImportResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not an import that was kept, or in a book this person cannot open", body = ErrorBody),
        (status = 409, description = "Nothing was undone. refused: an entry changed since the import; read it again, and blocked_by says which ones and why. conflict: an entry changed at this moment", body = ErrorBody),
    )
)]
async fn undo_statement_import(
    State(state): State<ConfirmedImportState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<ConfirmedImportResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let request = UndoStatementImportRequest { book_id, id };
    let response = state.undo.handle(&actor, request).await?;
    Ok(Json(response.into()))
}
