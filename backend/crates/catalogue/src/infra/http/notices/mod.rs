use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use super::request::{code, requests};
use crate::application::usecases::request::{AddressRequests, NewsKind, Notices};
use crate::context::CatalogueContext;

#[derive(OpenApi)]
#[openapi(paths(get_catalogue_notices))]
pub struct ApiDoc;

pub fn router(context: &CatalogueContext) -> Router {
    Router::new()
        .route("/catalogue/notices", get(get_catalogue_notices))
        .with_state(requests(context))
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

impl From<Notices> for CatalogueNoticesDto {
    fn from(notices: Notices) -> Self {
        let lines = notices.lines.into_iter().map(|news| CatalogueNoticeDto {
            kind: match news.kind {
                NewsKind::Asked => CatalogueNoticeKindDto::Asked,
                NewsKind::Released => CatalogueNoticeKindDto::Released,
            },
            request_id: news.request_id,
            code: code(news.code_number),
            professional_name: news.professional_name,
        });
        Self {
            offers_to_confirm: notices.offers_to_confirm,
            waiting_requests: notices.waiting_requests,
            lines: lines.collect(),
        }
    }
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
    State(requests): State<AddressRequests>,
    actor: Actor,
) -> Result<Json<CatalogueNoticesResponse>, UseCaseError> {
    let data = requests.notices(&actor).await?.into();
    Ok(Json(CatalogueNoticesResponse { data }))
}
