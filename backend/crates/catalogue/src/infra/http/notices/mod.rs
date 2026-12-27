use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use super::closed;
use crate::context::CatalogueContext;

#[derive(OpenApi)]
#[openapi(paths(get_catalogue_notices))]
pub struct ApiDoc;

pub fn router(_context: &CatalogueContext) -> Router {
    Router::new().route("/catalogue/notices", get(get_catalogue_notices))
}

/// `asked`: somebody asked for the address of an own property. `released`: a request of the account was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CatalogueNoticeKindDto {
    Asked,
    Released,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueNoticeDto {
    kind: CatalogueNoticeKindDto,
    request_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    /// Of the other side.
    professional_name: String,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Only what nobody of the account opened yet")]
pub struct CatalogueNoticesDto {
    /// After a restore, the offers that wait for the captor.
    offers_to_confirm: u32,
    /// Requests that wait for an answer of the account.
    waiting_requests: u64,
    /// Oldest first.
    #[schema(max_items = 5)]
    lines: Vec<CatalogueNoticeDto>,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueNoticesResponse {
    data: CatalogueNoticesDto,
}

#[utoipa::path(
    get,
    path = "/catalogue/notices",
    tag = "catalogue",
    operation_id = "getCatalogueNotices",
    responses(
        (status = 200, description = "What to show on the home page", body = CatalogueNoticesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part", body = ErrorBody),
    )
)]
async fn get_catalogue_notices(
    _actor: Actor,
) -> Result<Json<CatalogueNoticesResponse>, UseCaseError> {
    closed()
}
