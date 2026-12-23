mod dto;

use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::OpenApi;

use self::dto::{ReconciliationQuery, ReconciliationResponse};
use crate::application::usecases::reconciliation::get::GetReconciliationUseCase;
use crate::context::FinanceContext;

#[derive(OpenApi)]
#[openapi(paths(get_reconciliation))]
pub struct ApiDoc;

pub fn router(context: &FinanceContext) -> Router {
    let use_case = GetReconciliationUseCase::new(
        context.book_access(),
        context.entry_repository(),
        context.transfer_repository(),
    );
    Router::new()
        .route("/finance/reconciliation", get(get_reconciliation))
        .with_state(Arc::new(use_case))
}

#[utoipa::path(
    get,
    path = "/finance/reconciliation",
    tag = "finance",
    operation_id = "getReconciliation",
    params(ReconciliationQuery),
    responses(
        (status = 200, description = "The withdrawals and contributions of the company in the year, oldest first: those without a pair, or with paired=true those that have one. A pair in any other book counts", body = ReconciliationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No finance access", body = ErrorBody),
        (status = 404, description = "One of the books is not one this person can open", body = ErrorBody),
        (status = 422, description = "Invalid query, or a book of the wrong kind (field company_book or personal_book)", body = ErrorBody),
    )
)]
async fn get_reconciliation(
    State(use_case): State<Arc<GetReconciliationUseCase>>,
    actor: Actor,
    query: Result<Query<ReconciliationQuery>, QueryRejection>,
) -> Result<Json<ReconciliationResponse>, UseCaseError> {
    let Query(query) = query?;
    let response = use_case.handle(&actor, query.try_into()?).await?;
    Ok(Json(response.into()))
}
