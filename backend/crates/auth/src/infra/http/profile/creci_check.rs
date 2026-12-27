#![allow(
    dead_code,
    reason = "the contract of part A of the CRECI check, still without what answers it"
)]

use axum::Json;
use axum::extract::rejection::JsonRejection;
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, Channel, ErrorBody, UseCaseError};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::dto::ProfileResponse;

#[derive(Serialize, ToSchema)]
pub struct CreciCheckDto {
    /// not_asked, waiting, request_changed, checked, data_changed, refused or suspended
    #[schema(example = "waiting")]
    state: &'static str,
    /// The day it was asked for, while it waits, or decided. Null for not_asked.
    #[serde(with = "time::serde::rfc3339::option")]
    since: Option<OffsetDateTime>,
    /// Only of refused and suspended.
    #[schema(example = "not_found")]
    reason: Option<&'static str>,
    /// The text of our team, only with the reason other.
    message: Option<String>,
    /// What to fill in before asking, in the order of the screen.
    #[schema(example = json!(["full_name", "professional_name", "document", "creci_number", "creci_state", "creci_type", "creci_status", "creci_card"]))]
    missing: Vec<&'static str>,
    /// The last 20, newest first. Never who of our team it was.
    history: Vec<CreciCheckEventDto>,
}

#[derive(Serialize, ToSchema)]
struct CreciCheckEventDto {
    /// asked, card_opened, approved, refused or suspended
    #[schema(example = "asked")]
    event: &'static str,
    creci_number: String,
    creci_state: String,
    reason: Option<&'static str>,
    message: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
}

/// The two versions that the screen shows: with another one, what would be compared is not what the person saw.
#[derive(Deserialize, ToSchema)]
pub struct CreciCheckRequestBody {
    identification_version: i32,
    creci_version: i32,
}

#[utoipa::path(
    post,
    path = "/profile/creci-check-requests",
    tag = "profile",
    operation_id = "requestCreciCheck",
    request_body = CreciCheckRequestBody,
    responses(
        (status = 200, description = "Our team may open the card from now on; the whole profile comes back", body = ProfileResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet, or not the web channel", body = ErrorBody),
        (status = 404, description = "The review is off, or does not reach this account", body = ErrorBody),
        (status = 409, description = "conflict: the profile was saved by another session. refused: already waiting or checked", body = ErrorBody),
        (status = 422, description = "The first of the missing items, on its field", body = ErrorBody),
        (status = 429, description = "More than 5 requests today, with Retry-After", body = ErrorBody),
    )
)]
pub async fn request_creci_check(
    actor: Actor,
    body: Result<Json<CreciCheckRequestBody>, JsonRejection>,
) -> Result<Json<ProfileResponse>, UseCaseError> {
    if actor.channel() != Channel::Web {
        return Err(UseCaseError::Forbidden);
    }
    let Json(_) = body?;
    Err(UseCaseError::NotFound("route"))
}
