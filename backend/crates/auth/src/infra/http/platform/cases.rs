#![allow(
    dead_code,
    reason = "the contract of part B2 of the CRECI check, still without what answers it"
)]

use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, PageMeta, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::only;
use crate::context::AuthContext;

#[derive(OpenApi)]
#[openapi(paths(
    list_creci_checks,
    search_creci_checks,
    get_creci_check,
    get_creci_check_photo,
    open_creci_card,
    approve_creci_check,
    refuse_creci_check,
    suspend_creci_check
))]
pub struct ApiDoc;

pub fn router(_: &AuthContext) -> Router {
    Router::new()
        .route("/creci-checks", only(get(list_creci_checks)))
        .route("/creci-checks/search", only(get(search_creci_checks)))
        .route("/creci-checks/{user_id}", only(get(get_creci_check)))
        .route(
            "/creci-checks/{user_id}/photo",
            only(get(get_creci_check_photo)),
        )
        .route(
            "/creci-checks/{user_id}/card-views",
            only(post(open_creci_card)),
        )
        .route(
            "/creci-checks/{user_id}/approval",
            only(post(approve_creci_check)),
        )
        .route(
            "/creci-checks/{user_id}/refusal",
            only(post(refuse_creci_check)),
        )
        .route(
            "/creci-checks/{user_id}/suspension",
            only(post(suspend_creci_check)),
        )
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListCreciChecksQuery {
    /// waiting or due
    list: String,
    page: Option<u32>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct SearchCreciChecksQuery {
    /// The two letters of the state
    state: String,
    /// The whole number. Spaces, dots, case and the zeros on the left do not matter
    number: String,
}

#[derive(Serialize, ToSchema)]
struct CreciCheckListResponse {
    data: Vec<CreciCheckRowDto>,
    counts: CreciCheckCountsDto,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
struct CreciCheckCountsDto {
    waiting: u64,
    due: u64,
}

#[derive(Serialize, ToSchema)]
struct CreciCheckSearchResponse {
    data: Vec<CreciCheckRowDto>,
}

#[derive(Serialize, ToSchema)]
struct CreciCheckRowDto {
    user_id: Uuid,
    /// One of the person who asks has no link.
    is_own: bool,
    /// waiting, request_changed, checked, data_changed, refused or suspended
    #[schema(example = "waiting")]
    state: &'static str,
    full_name: String,
    creci_number: String,
    creci_state: String,
    #[schema(example = "individual")]
    creci_type: &'static str,
    #[serde(with = "time::serde::rfc3339::option")]
    asked_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    decided_at: Option<OffsetDateTime>,
    #[schema(format = Date)]
    check_again_on: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct CreciCaseResponse {
    data: CreciCaseDto,
}

#[derive(Serialize, ToSchema)]
struct CreciCaseDto {
    user_id: Uuid,
    /// Goes back in the approval and in the refusal.
    version: i64,
    is_own: bool,
    /// The same of the list.
    #[schema(example = "waiting")]
    state: &'static str,
    full_name: String,
    professional_name: String,
    document: CreciCaseDocumentDto,
    creci_number: String,
    creci_state: String,
    #[schema(example = "individual")]
    creci_type: &'static str,
    has_photo: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    asked_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    decided_at: Option<OffsetDateTime>,
    #[schema(format = Date)]
    check_again_on: Option<String>,
    /// The day that an approval of today would write.
    #[schema(format = Date)]
    next_check_on: String,
    #[schema(example = "not_found")]
    reason: Option<&'static str>,
    message: Option<String>,
    /// Another person is checked with this number. Goes back in the approval.
    same_number: bool,
    was_refused_or_suspended: bool,
    /// Was approved some day, and is not suspended now.
    can_be_suspended: bool,
    /// By who asks, after this request: without it there is no approval.
    is_card_opened: bool,
    /// The last 20, newest first.
    history: Vec<CreciCaseEventDto>,
}

/// Never the whole number.
#[derive(Serialize, ToSchema)]
struct CreciCaseDocumentDto {
    #[schema(example = "cpf")]
    r#type: &'static str,
    #[schema(example = "25")]
    ending: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct CreciCaseEventDto {
    /// asked, card_opened, approved, refused or suspended
    #[schema(example = "approved")]
    event: &'static str,
    creci_number: String,
    creci_state: String,
    reason: Option<&'static str>,
    message: Option<String>,
    #[schema(example = "council_search")]
    source: Option<&'static str>,
    /// Who of the team. Null when it was the broker, or somebody whose login was erased.
    team_user_name: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
}

#[derive(Deserialize, ToSchema)]
struct CreciApprovalBody {
    version: i64,
    /// council_search, council_certificate or council_contact
    #[schema(example = "council_search")]
    source: String,
    /// The number, the state and the type are the same.
    confirms_registration: bool,
    confirms_name: bool,
    /// The council shows it as active.
    confirms_active: bool,
    /// The photo and the name of the card are of the person. Asked only when a request waits.
    #[serde(default)]
    confirms_card: bool,
    /// The sign that the person saw in the case. Another one now is a 409.
    same_number: bool,
}

#[derive(Deserialize, ToSchema)]
struct CreciRefusalBody {
    version: i64,
    /// card_unreadable, registration_differs, name_differs, not_found, not_active or other
    #[schema(example = "not_found")]
    reason: String,
    /// Only, and always, with other: from 10 to 300 characters, that the broker reads.
    message: Option<String>,
}

#[derive(Deserialize, ToSchema)]
struct CreciSuspensionBody {
    /// registration_differs, name_differs, not_found, not_active, reported or other
    #[schema(example = "reported")]
    reason: String,
    /// Only, and always, with other: from 10 to 300 characters, that the broker reads.
    message: Option<String>,
}

#[utoipa::path(
    get,
    path = "/platform/creci-checks",
    tag = "platform",
    operation_id = "listCreciChecks",
    params(ListCreciChecksQuery),
    responses(
        (status = 200, description = "20 in a page, the oldest first: the requests that wait and whose data did not change, or who has to be checked again today or before. The counts are of the two lists", body = CreciCheckListResponse),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_creci_checks() -> Result<Json<CreciCheckListResponse>, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    get,
    path = "/platform/creci-checks/search",
    tag = "platform",
    operation_id = "searchCreciChecks",
    params(SearchCreciChecksQuery),
    responses(
        (status = 200, description = "Who was already decided with exactly this number, now or in their history. Up to 20", body = CreciCheckSearchResponse),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
        (status = 429, description = "More than 30 searches in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn search_creci_checks() -> Result<Json<CreciCheckSearchResponse>, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    get,
    path = "/platform/creci-checks/{user_id}",
    tag = "platform",
    operation_id = "getCreciCheck",
    params(("user_id" = Uuid, Path)),
    responses(
        (status = 200, description = "What is compared, and nothing else of the person: no e-mail, phone, address, account nor link to a file", body = CreciCaseResponse),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team, or somebody who never asked", body = ErrorBody),
        (status = 429, description = "More than 60 cases in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn get_creci_check() -> Result<Json<CreciCaseResponse>, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    get,
    path = "/platform/creci-checks/{user_id}/photo",
    tag = "platform",
    operation_id = "getCreciCheckPhoto",
    params(("user_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The photo of the profile, without metadata", body = Vec<u8>, content_type = "image/webp"),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team, somebody who never asked, or without a photo", body = ErrorBody),
        (status = 422, description = "The photo cannot be read", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn get_creci_check_photo() -> Result<Response, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    post,
    path = "/platform/creci-checks/{user_id}/card-views",
    tag = "platform",
    operation_id = "openCreciCard",
    params(("user_id" = Uuid, Path)),
    responses(
        (status = 200, description = "The card, without metadata. The look is recorded before the photo is read, and stays when this answer fails", body = Vec<u8>, content_type = "image/webp"),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team, or somebody who never asked", body = ErrorBody),
        (status = 409, description = "No request of these data waits, or it is of the person who asks (refused)", body = ErrorBody),
        (status = 422, description = "The photo cannot be read, on card", body = ErrorBody),
        (status = 429, description = "More than 30 cards in an hour, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn open_creci_card() -> Result<Response, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    post,
    path = "/platform/creci-checks/{user_id}/approval",
    tag = "platform",
    operation_id = "approveCreciCheck",
    params(("user_id" = Uuid, Path)),
    request_body = CreciApprovalBody,
    responses(
        (status = 204, description = "Checked, and the person gets an e-mail"),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team, or somebody who never asked", body = ErrorBody),
        (status = 409, description = "conflict: decided by somebody else, the data changed, or another person was checked with this number. refused: their own request, or a card that they did not open", body = ErrorBody),
        (status = 422, description = "Without a source, or without one of the confirmations", body = ErrorBody),
        (status = 429, description = "More than 30 decisions in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn approve_creci_check() -> Result<StatusCode, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    post,
    path = "/platform/creci-checks/{user_id}/refusal",
    tag = "platform",
    operation_id = "refuseCreciCheck",
    params(("user_id" = Uuid, Path)),
    request_body = CreciRefusalBody,
    responses(
        (status = 204, description = "Refused, and the person gets an e-mail"),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team, or somebody who never asked", body = ErrorBody),
        (status = 409, description = "conflict: decided by somebody else, or the data changed. refused: their own request", body = ErrorBody),
        (status = 422, description = "A reason that does not serve, or the text of other", body = ErrorBody),
        (status = 429, description = "More than 30 decisions in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn refuse_creci_check() -> Result<StatusCode, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}

#[utoipa::path(
    post,
    path = "/platform/creci-checks/{user_id}/suspension",
    tag = "platform",
    operation_id = "suspendCreciCheck",
    params(("user_id" = Uuid, Path)),
    request_body = CreciSuspensionBody,
    responses(
        (status = 204, description = "Suspended whatever changed meanwhile, and the person gets an e-mail. Repeating is the same suspension"),
        (status = 403, description = "platform_entry_required, two_factor_required or terms_outdated", body = ErrorBody),
        (status = 404, description = "Not of our team, or somebody who never asked", body = ErrorBody),
        (status = 409, description = "refused: their own, or somebody who was never approved", body = ErrorBody),
        (status = 422, description = "A reason that does not serve, or the text of other", body = ErrorBody),
        (status = 429, description = "More than 30 decisions in an hour, with Retry-After", body = ErrorBody),
    )
)]
async fn suspend_creci_check() -> Result<StatusCode, UseCaseError> {
    Err(UseCaseError::NotFound("route"))
}
