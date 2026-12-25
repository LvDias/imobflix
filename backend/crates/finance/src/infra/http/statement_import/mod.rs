mod dto;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use utoipa::OpenApi;
use uuid::Uuid;

use self::dto::{
    ConfirmStatementImportBody, ConfirmedStatementResponse, RegisterStatementImportQuery,
    RegisteredStatementResponse, StatementImportResponse,
};
use crate::application::usecases::statement_import::StatementImportDesk;
use crate::application::usecases::statement_import::confirm::ConfirmStatementImportUseCase;
use crate::application::usecases::statement_import::get::{
    GetStatementImportRequest, GetStatementImportUseCase,
};
use crate::application::usecases::statement_import::register::{
    RegisterStatementImportUseCase, RegisteredStatement,
};
use crate::context::FinanceContext;
use crate::enterprise::entities::{MAX_BYTES, too_large};
use crate::infra::database::{PostgresEntryListRepository, PostgresStatementImportRepository};

#[derive(OpenApi)]
#[openapi(paths(
    register_statement_import,
    get_statement_import,
    confirm_statement_import
))]
pub struct ApiDoc;

#[derive(Clone)]
struct StatementImportState {
    confirm: Arc<ConfirmStatementImportUseCase>,
    get: Arc<GetStatementImportUseCase>,
    register: Arc<RegisterStatementImportUseCase>,
}

pub fn router(context: &FinanceContext) -> Router {
    let desk = StatementImportDesk::new(
        context.book_access(),
        context.entry_repository(),
        Arc::new(PostgresEntryListRepository::new(context.pool.clone())),
        Arc::new(PostgresStatementImportRepository::new(context.pool.clone())),
    );
    let state = StatementImportState {
        confirm: Arc::new(ConfirmStatementImportUseCase::new(desk.clone())),
        get: Arc::new(GetStatementImportUseCase::new(desk.clone())),
        register: Arc::new(RegisterStatementImportUseCase::new(desk)),
    };
    Router::new()
        .route(
            "/finance/books/{book_id}/statement-imports",
            post(register_statement_import).layer(DefaultBodyLimit::max(MAX_BYTES)),
        )
        .route(
            "/finance/books/{book_id}/statement-imports/{id}",
            get(get_statement_import),
        )
        .route(
            "/finance/books/{book_id}/statement-imports/{id}/confirmation",
            post(confirm_statement_import).layer(DefaultBodyLimit::max(MAX_CONFIRMATION_BYTES)),
        )
        .with_state(state)
}

const MAX_CONFIRMATION_BYTES: usize = 2 * 1024 * 1024;

fn ids<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(ids)| ids)
        .map_err(|_| UseCaseError::NotFound("statement import"))
}

fn unreadable_file(rejection: BytesRejection) -> UseCaseError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        too_large()
    } else {
        UseCaseError::validation("file", "O envio falhou. Tente de novo.")
    }
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/statement-imports",
    tag = "finance",
    operation_id = "registerStatementImport",
    params(("book_id" = Uuid, Path), RegisterStatementImportQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "Raw bytes of an OFX or CSV file, up to 5 MB and 5.000 lines. The format is recognized by the content, and the file is not stored. For CSV, the columns count from 0: date_column, description_column and either amount_column, with the sign, or credit_column and debit_column. has_header skips the first line"),
    responses(
        (status = 201, description = "The preview, only of who sent the file, for 24 hours. No entry was created", body = RegisteredStatementResponse),
        (status = 200, description = "A CSV file without columns: its first lines and the columns recognized. Nothing was kept", body = RegisteredStatementResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Not a book this person can open", body = ErrorBody),
        (status = 409, description = "server_full, with the message to show: the disk is almost full", body = ErrorBody),
        (status = 422, description = "Field file: wrong type, too large, too many lines, empty or unreadable. Field account or a column: not a valid choice", body = ErrorBody),
        (status = 429, description = "30 previews of this person are still open, or too many files are being sent now, with Retry-After", body = ErrorBody),
    )
)]
async fn register_statement_import(
    State(state): State<StatementImportState>,
    actor: Actor,
    path: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<RegisterStatementImportQuery>, QueryRejection>,
    bytes: Result<Bytes, BytesRejection>,
) -> Result<(StatusCode, Json<RegisteredStatementResponse>), UseCaseError> {
    let book_id = ids(path)?;
    let Query(query) = query?;
    let bytes = bytes.map_err(unreadable_file)?;
    let request = query.request(book_id, bytes.into(), clock::now())?;
    let registered = state.register.handle(&actor, request).await?.data;
    let status = match registered {
        RegisteredStatement::Preview(_) => StatusCode::CREATED,
        RegisteredStatement::ColumnsToChoose(_) => StatusCode::OK,
    };
    Ok((status, Json(registered.into())))
}

#[utoipa::path(
    get,
    path = "/finance/books/{book_id}/statement-imports/{id}",
    tag = "finance",
    operation_id = "getStatementImport",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Every line of the file, at most 5.000, not paginated. The situations are those of now", body = StatementImportResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Expired, confirmed, created by someone else or in a book this person cannot open", body = ErrorBody),
    )
)]
async fn get_statement_import(
    State(state): State<StatementImportState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<Json<StatementImportResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let request = GetStatementImportRequest {
        book_id,
        id,
        now: clock::now(),
    };
    let response = state.get.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/finance/books/{book_id}/statement-imports/{id}/confirmation",
    tag = "finance",
    operation_id = "confirmStatementImport",
    params(("book_id" = Uuid, Path), ("id" = Uuid, Path)),
    request_body = ConfirmStatementImportBody,
    responses(
        (status = 200, description = "Every chosen line is now a settled entry, new or one that was Aguardando, and the preview is gone. Repeating it changes nothing and gives the same answer", body = ConfirmedStatementResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "Expired, created by someone else or in a book this person cannot open, or an entry of a repeated confirmation is no longer there", body = ErrorBody),
        (status = 409, description = "Nothing was saved: read the preview again. refused: lines changed their situation, or settles_entry_id is not an entry that can be settled and is suggested now for its line, whatever the reason. commission_changed: an installment of settles_with_other_amount is not as the person saw it; choose it again. conflict: the book changed during the confirmation", body = ErrorBody),
        (status = 422, description = "Nothing was saved. account: it was removed after the preview. lines: none was chosen. lines[i].category: missing, of another book or of the other direction, or sent with an entry to settle, i being the position in the request. lines[i].number and lines[i].situation: a line that cannot be chosen. lines[i].settles_with_other_amount: money that went out, sent with settles_entry_id, or an installment that another line has too", body = ErrorBody),
    )
)]
async fn confirm_statement_import(
    State(state): State<StatementImportState>,
    actor: Actor,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<Json<ConfirmStatementImportBody>, JsonRejection>,
) -> Result<Json<ConfirmedStatementResponse>, UseCaseError> {
    let (book_id, id) = ids(path)?;
    let Json(body) = body?;
    let request = body.request(book_id, id, clock::now());
    let response = state.confirm.handle(&actor, request).await?;
    Ok(Json(response.data.into()))
}
