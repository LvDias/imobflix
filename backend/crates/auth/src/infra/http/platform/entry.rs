#![allow(
    dead_code,
    reason = "the contract of part B1 of the CRECI check, still without what answers it"
)]

use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, UseCaseError};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};

use super::only;
use crate::context::AuthContext;

#[derive(OpenApi)]
#[openapi(paths(get_platform_entry, enter_platform))]
pub struct ApiDoc;

pub fn router(_: &AuthContext) -> Router {
    Router::new()
        .route("/entry", only(get(get_platform_entry)))
        .route("/entries", only(post(enter_platform)))
}

#[derive(Serialize, ToSchema)]
struct PlatformEntryResponse {
    data: PlatformEntryDto,
}

#[derive(Serialize, ToSchema)]
struct PlatformEntryDto {
    /// The two steps are on, and are still the ones the person had when we added them.
    has_two_factor: bool,
    /// Null without a valid entry in this session.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required)]
    entered_until: Option<OffsetDateTime>,
}

#[derive(Deserialize, ToSchema)]
struct PlatformEntryBody {
    #[serde(default)]
    password: String,
    /// Of the app, or a recovery one.
    #[serde(default)]
    code: String,
}

#[utoipa::path(
    get,
    path = "/platform/entry",
    tag = "platform",
    operation_id = "getPlatformEntry",
    responses(
        (status = 200, description = "Whether this person of our team may enter, and until when they already did", body = PlatformEntryResponse),
        (status = 403, description = "terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team, whatever is wrong with the request: never 401", body = ErrorBody),
    )
)]
async fn get_platform_entry() -> Result<Json<PlatformEntryResponse>, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    post,
    path = "/platform/entries",
    tag = "platform",
    operation_id = "enterPlatform",
    request_body = PlatformEntryBody,
    responses(
        (status = 200, description = "Entered for 4 hours, only in this session. The code serves once", body = PlatformEntryResponse),
        (status = 403, description = "two_factor_required before looking at the password, or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team", body = ErrorBody),
        (status = 422, description = "Wrong password, on password; or a code that does not serve, on code", body = ErrorBody),
        (status = 429, description = "Too many attempts, with Retry-After", body = ErrorBody),
    )
)]
async fn enter_platform() -> Result<Json<PlatformEntryResponse>, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}
