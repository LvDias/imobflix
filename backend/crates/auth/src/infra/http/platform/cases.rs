use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{
    ErrorBody, FilePreview, FileType, PageMeta, SignedInUser, UseCaseError, clock,
};
use time::{Date, OffsetDateTime};
use tokio::sync::Semaphore;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::only;
use crate::application::repositories::traits::platform_case_repository::{
    CaseEvent, CaseFile, PersonCheck,
};
use crate::application::usecases::platform::cases::decide::{
    ApproveCreciCheckRequest, DecideCreciCheckUseCase, RefuseCreciCheckRequest,
    SuspendCreciCheckRequest,
};
use crate::application::usecases::platform::cases::get::GetCreciCheckUseCase;
use crate::application::usecases::platform::cases::list::{
    ListCreciChecksRequest, ListCreciChecksUseCase,
};
use crate::application::usecases::platform::cases::photos::OpenPhotosUseCase;
use crate::application::usecases::platform::cases::search::{
    SearchCreciChecksRequest, SearchCreciChecksUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::entities::creci_check::{
    CreciCheck, CreciCheckState, Outcome, Reason, check_again_on,
};
use crate::enterprise::value_objects::{CreciCheckSource, Document};
use crate::infra::database::postgres_platform_case_repository::PostgresPlatformCaseRepository;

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

#[derive(Clone)]
struct CasesState {
    list: Arc<ListCreciChecksUseCase>,
    search: Arc<SearchCreciChecksUseCase>,
    get: Arc<GetCreciCheckUseCase>,
    photos: Arc<OpenPhotosUseCase>,
    decide: Arc<DecideCreciCheckUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let repository = Arc::new(PostgresPlatformCaseRepository::new(context.pool.clone()));
    let limits = &context.config.limits;
    let state = CasesState {
        list: Arc::new(ListCreciChecksUseCase {
            repository: repository.clone(),
        }),
        search: Arc::new(SearchCreciChecksUseCase {
            repository: repository.clone(),
            rate_limiter: context.rate_limiter.clone(),
            searches_per_team_user: limits.creci_searches_per_team_user,
        }),
        get: Arc::new(GetCreciCheckUseCase {
            repository: repository.clone(),
            rate_limiter: context.rate_limiter.clone(),
            cases_per_team_user: limits.creci_cases_per_team_user,
        }),
        photos: Arc::new(OpenPhotosUseCase {
            repository: repository.clone(),
            storage: context.storage.clone(),
            photo_cleaner: context.photo_cleaner.clone(),
            rate_limiter: context.rate_limiter.clone(),
            cards_per_team_user: limits.cards_opened_per_team_user,
            photos_per_team_user: limits.creci_photos_per_team_user,
            turn: Semaphore::new(1),
        }),
        decide: Arc::new(DecideCreciCheckUseCase {
            repository,
            rate_limiter: context.rate_limiter.clone(),
            decisions_per_team_user: limits.creci_decisions_per_team_user,
        }),
    };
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
        .with_state(state)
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
    /// One of the person who asks, also through another login with the same document. It has no link.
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
    /// Another person is checked, or was suspended, with this number. Goes back in the approval.
    same_number: bool,
    /// In this login.
    was_refused_or_suspended: bool,
    /// Another login with the same document, which may be of another person.
    same_document_refused: bool,
    /// Was approved some day, and is not suspended now.
    can_be_suspended: bool,
    /// By who asks, after this request, and the photo came: without it there is no approval.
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

fn iso(day: Date) -> String {
    day.to_string()
}

fn day_to_check_again(check: &CreciCheck) -> Option<String> {
    match check.decision.as_ref().map(|decision| &decision.outcome) {
        Some(Outcome::Approved { check_again_on, .. }) => Some(iso(*check_again_on)),
        _ => None,
    }
}

impl CreciCheckRowDto {
    fn new(person: PersonCheck) -> Self {
        let check = person.check;
        Self {
            user_id: check.user_id,
            is_own: person.is_own,
            state: person.state.as_str(),
            asked_at: check.waiting.as_ref().map(|waiting| waiting.asked_at),
            decided_at: check.decision.as_ref().map(|decision| decision.decided_at),
            check_again_on: day_to_check_again(&check),
            full_name: check.data.full_name,
            creci_number: check.data.creci_number,
            creci_state: check.data.creci_state,
            creci_type: check.data.creci_type.as_str(),
        }
    }
}

impl CreciCaseDto {
    fn new(case: CaseFile, now: OffsetDateTime) -> Self {
        let facts = case.facts;
        let check = facts.check;
        let asked_at = check.waiting.as_ref().map(|waiting| waiting.asked_at);
        let reason = check
            .decision
            .as_ref()
            .and_then(|decision| decision.outcome.reason());
        let is_suspended = facts.state == CreciCheckState::Suspended;
        Self {
            user_id: check.user_id,
            version: check.version,
            is_own: facts.is_own,
            state: facts.state.as_str(),
            document: (&check.data.document).into(),
            has_photo: case.has_photo,
            asked_at,
            decided_at: check.decision.as_ref().map(|decision| decision.decided_at),
            check_again_on: day_to_check_again(&check),
            next_check_on: iso(check_again_on(now)),
            reason: reason.map(|reason| reason.code().as_str()),
            message: reason.and_then(Reason::message).map(String::from),
            same_number: facts.same_number,
            was_refused_or_suspended: facts.was_refused_or_suspended,
            same_document_refused: facts.same_document_refused,
            can_be_suspended: facts.was_ever_approved && !is_suspended,
            is_card_opened: asked_at.is_some() && facts.card_shown_at >= asked_at,
            history: case.history.into_iter().map(Into::into).collect(),
            full_name: check.data.full_name,
            professional_name: check.data.professional_name,
            creci_number: check.data.creci_number,
            creci_state: check.data.creci_state,
            creci_type: check.data.creci_type.as_str(),
        }
    }
}

impl From<&Document> for CreciCaseDocumentDto {
    fn from(document: &Document) -> Self {
        let number = document.number();
        let ending = number.len().checked_sub(2);
        Self {
            r#type: document.document_type().as_str(),
            ending: ending.and_then(|from| number.get(from..)).map(String::from),
        }
    }
}

impl From<CaseEvent> for CreciCaseEventDto {
    fn from(line: CaseEvent) -> Self {
        let event = line.event;
        let reason = event.reason.as_ref();
        Self {
            event: event.kind.as_str(),
            reason: reason.map(|reason| reason.code().as_str()),
            message: reason.and_then(Reason::message).map(String::from),
            source: event.source.map(CreciCheckSource::as_str),
            team_user_name: line.team_user_name,
            occurred_at: event.occurred_at,
            creci_number: event.creci_number,
            creci_state: event.creci_state,
        }
    }
}

/// An id that is not one is somebody who is not there.
fn person(user_id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    match user_id {
        Ok(Path(user_id)) => Ok(user_id),
        Err(_) => Err(UseCaseError::NotFound("creci check")),
    }
}

fn webp(photo: Vec<u8>) -> Response {
    let file_type = FileType::Webp;
    let file = photo.into();
    FilePreview { file_type, file }.into_response()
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
async fn list_creci_checks(
    State(state): State<CasesState>,
    team: SignedInUser,
    query: Result<Query<ListCreciChecksQuery>, QueryRejection>,
) -> Result<Json<CreciCheckListResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = ListCreciChecksRequest {
        list: query.list,
        page: query.page,
    };
    let response = state.list.handle(&team, request).await?;
    let rows = response.data.into_iter();
    Ok(Json(CreciCheckListResponse {
        data: rows.map(CreciCheckRowDto::new).collect(),
        counts: CreciCheckCountsDto {
            waiting: response.waiting,
            due: response.due,
        },
        meta: response.meta,
    }))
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
async fn search_creci_checks(
    State(state): State<CasesState>,
    team: SignedInUser,
    query: Result<Query<SearchCreciChecksQuery>, QueryRejection>,
) -> Result<Json<CreciCheckSearchResponse>, UseCaseError> {
    let Query(query) = query?;
    let request = SearchCreciChecksRequest {
        state: query.state,
        number: query.number,
    };
    let found = state.search.handle(&team, request).await?.into_iter();
    Ok(Json(CreciCheckSearchResponse {
        data: found.map(CreciCheckRowDto::new).collect(),
    }))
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
async fn get_creci_check(
    State(state): State<CasesState>,
    team: SignedInUser,
    user_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CreciCaseResponse>, UseCaseError> {
    let case = state.get.handle(&team, person(user_id)?).await?;
    Ok(Json(CreciCaseResponse {
        data: CreciCaseDto::new(case, clock::now()),
    }))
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
        (status = 429, description = "More than 60 photos in an hour, with Retry-After", body = ErrorBody),
        (status = 502, description = "Storage unavailable", body = ErrorBody),
    )
)]
async fn get_creci_check_photo(
    State(state): State<CasesState>,
    team: SignedInUser,
    user_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let user_id = person(user_id)?;
    Ok(webp(state.photos.profile_photo(&team, user_id).await?))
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
async fn open_creci_card(
    State(state): State<CasesState>,
    team: SignedInUser,
    user_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let user_id = person(user_id)?;
    Ok(webp(state.photos.card(&team, user_id).await?))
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
async fn approve_creci_check(
    State(state): State<CasesState>,
    team: SignedInUser,
    user_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<CreciApprovalBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let user_id = person(user_id)?;
    let Json(body) = body?;
    let request = ApproveCreciCheckRequest {
        version: body.version,
        source: body.source,
        confirms_registration: body.confirms_registration,
        confirms_name: body.confirms_name,
        confirms_active: body.confirms_active,
        confirms_card: body.confirms_card,
        same_number: body.same_number,
    };
    state.decide.approve(&team, user_id, request).await?;
    Ok(StatusCode::NO_CONTENT)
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
async fn refuse_creci_check(
    State(state): State<CasesState>,
    team: SignedInUser,
    user_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<CreciRefusalBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let user_id = person(user_id)?;
    let Json(body) = body?;
    let request = RefuseCreciCheckRequest {
        version: body.version,
        reason: body.reason,
        message: body.message,
    };
    state.decide.refuse(&team, user_id, request).await?;
    Ok(StatusCode::NO_CONTENT)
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
async fn suspend_creci_check(
    State(state): State<CasesState>,
    team: SignedInUser,
    user_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<CreciSuspensionBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let user_id = person(user_id)?;
    let Json(body) = body?;
    let request = SuspendCreciCheckRequest {
        reason: body.reason,
        message: body.message,
    };
    state.decide.suspend(&team, user_id, request).await?;
    Ok(StatusCode::NO_CONTENT)
}
