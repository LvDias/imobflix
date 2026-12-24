use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, PageMeta, PageRequest, SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};

use crate::application::usecases::terms::accept::{AcceptTermsRequest, AcceptTermsUseCase};
use crate::application::usecases::terms::dismiss_notice::{
    DismissTermsNoticeRequest, DismissTermsNoticeUseCase,
};
use crate::application::usecases::terms::list_accepted::{
    ListAcceptedTermsRequest, ListAcceptedTermsUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::entities::{TermsAcceptance, TermsSchedule};

#[derive(OpenApi)]
#[openapi(paths(get_terms, accept_terms, list_accepted_terms, dismiss_terms_notice))]
pub struct ApiDoc;

#[derive(Clone)]
struct TermsState {
    schedule: TermsSchedule,
    accept: Arc<AcceptTermsUseCase>,
    list_accepted: Arc<ListAcceptedTermsUseCase>,
    dismiss_notice: Arc<DismissTermsNoticeUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let check = context.terms_check();
    let state = TermsState {
        schedule: check.schedule.clone(),
        accept: Arc::new(AcceptTermsUseCase {
            schedule: check.schedule.clone(),
            terms_repository: check.terms_repository.clone(),
        }),
        dismiss_notice: Arc::new(DismissTermsNoticeUseCase {
            schedule: check.schedule,
            terms_repository: check.terms_repository.clone(),
        }),
        list_accepted: Arc::new(ListAcceptedTermsUseCase {
            terms_repository: check.terms_repository,
        }),
    };
    Router::new()
        .route("/terms", get(get_terms))
        .route(
            "/me/terms-acceptances",
            get(list_accepted_terms).post(accept_terms),
        )
        .route("/me/terms-notices", post(dismiss_terms_notice))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
struct TermsDto {
    #[schema(example = "0.1")]
    version: String,
}

#[derive(Serialize, ToSchema)]
struct TermsResponse {
    data: TermsDto,
}

#[derive(Deserialize, ToSchema)]
struct AcceptTermsBody {
    #[serde(default)]
    version: String,
    #[serde(default)]
    accepted: bool,
}

#[derive(Deserialize, ToSchema)]
struct DismissTermsNoticeBody {
    #[serde(default)]
    version: String,
}

#[derive(Serialize, ToSchema)]
struct TermsAcceptanceDto {
    version: String,
    #[serde(with = "time::serde::rfc3339")]
    accepted_at: OffsetDateTime,
}

impl From<TermsAcceptance> for TermsAcceptanceDto {
    fn from(acceptance: TermsAcceptance) -> Self {
        Self {
            version: acceptance.version,
            accepted_at: acceptance.accepted_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct TermsAcceptanceResponse {
    data: TermsAcceptanceDto,
}

#[derive(Serialize, ToSchema)]
struct TermsAcceptanceListResponse {
    data: Vec<TermsAcceptanceDto>,
    meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListAcceptedTermsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/terms",
    tag = "terms",
    operation_id = "getTerms",
    responses(
        (status = 200, description = "The version of the terms and of the privacy policy in force today, which a sign-up accepts", body = TermsResponse),
    )
)]
async fn get_terms(State(state): State<TermsState>) -> Json<TermsResponse> {
    let today = clock::business_date(clock::now());
    Json(TermsResponse {
        data: TermsDto {
            version: state.schedule.in_force(today).to_string(),
        },
    })
}

#[utoipa::path(
    post,
    path = "/me/terms-acceptances",
    tag = "terms",
    operation_id = "acceptTerms",
    request_body = AcceptTermsBody,
    responses(
        (status = 200, description = "Accepted by the caller, also before its date. Repeating it records nothing new", body = TermsAcceptanceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 409, description = "Not the last version announced: nothing is accepted (refused)", body = ErrorBody),
        (status = 422, description = "Not accepted (accepted)", body = ErrorBody),
    )
)]
async fn accept_terms(
    State(state): State<TermsState>,
    user: SignedInUser,
    body: Result<Json<AcceptTermsBody>, JsonRejection>,
) -> Result<Json<TermsAcceptanceResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = AcceptTermsRequest {
        version: body.version,
        accepted: body.accepted,
    };
    let response = state.accept.handle(user, request).await?;
    Ok(Json(TermsAcceptanceResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/me/terms-acceptances",
    tag = "terms",
    operation_id = "listAcceptedTerms",
    params(ListAcceptedTermsQuery),
    responses(
        (status = 200, description = "Every version the caller accepted, newest first", body = TermsAcceptanceListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_accepted_terms(
    State(state): State<TermsState>,
    user: SignedInUser,
    query: Result<Query<ListAcceptedTermsQuery>, QueryRejection>,
) -> Result<Json<TermsAcceptanceListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list_accepted
        .handle(user, ListAcceptedTermsRequest { page })
        .await?;
    Ok(Json(TermsAcceptanceListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/me/terms-notices",
    tag = "terms",
    operation_id = "dismissTermsNotice",
    request_body = DismissTermsNoticeBody,
    responses(
        (status = 204, description = "The caller saw the notice of that version, which accepts nothing. Repeating it changes nothing"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 409, description = "Not a version in force that only tells (refused)", body = ErrorBody),
    )
)]
async fn dismiss_terms_notice(
    State(state): State<TermsState>,
    user: SignedInUser,
    body: Result<Json<DismissTermsNoticeBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Json(body) = body?;
    let request = DismissTermsNoticeRequest {
        version: body.version,
    };
    state.dismiss_notice.handle(user, request).await?;
    Ok(StatusCode::NO_CONTENT)
}
