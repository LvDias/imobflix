use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, PageMeta, PageRequest, SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::pending_flow;
use crate::application::ports::Secrets;
use crate::application::second_step;
use crate::application::usecases::session::end::{EndSessionRequest, EndSessionUseCase};
use crate::application::usecases::session::end_all::EndAllSessionsUseCase;
use crate::application::usecases::session::get_current_user::{
    GetCurrentUserResponse, GetCurrentUserUseCase,
};
use crate::application::usecases::session::list::{ListSessionsRequest, ListSessionsUseCase};
use crate::application::usecases::session::refresh::{
    RefreshSessionRequest, RefreshSessionUseCase,
};
use crate::application::usecases::session::sign_in::{SignInOutcome, SignInRequest, SignInUseCase};
use crate::application::usecases::session::sign_out::{SignOutRequest, SignOutUseCase};
use crate::context::AuthContext;
use crate::enterprise::entities::Session;
use crate::infra::crypto::AccessTokenKeys;
use crate::infra::database::{
    PostgresMembershipRepository, PostgresSessionRepository, PostgresTwoFactorRepository,
    PostgresUserRepository,
};
use crate::infra::http::client_ip::ClientIp;
use crate::infra::http::cookies::{read_cookie, set_cookie};
use crate::infra::http::session_cookies::{REFRESH_COOKIE, clear_session_cookies, session_cookies};

#[cfg(test)]
pub(super) mod tests;

#[derive(OpenApi)]
#[openapi(paths(
    sign_in,
    refresh_session,
    sign_out,
    get_current_user,
    list_sessions,
    end_session,
    end_all_sessions
))]
pub struct ApiDoc;

#[derive(Clone)]
struct SessionState {
    sign_in: Arc<SignInUseCase>,
    refresh: Arc<RefreshSessionUseCase>,
    get_current_user: Arc<GetCurrentUserUseCase>,
    list: Arc<ListSessionsUseCase>,
    end: Arc<EndSessionUseCase>,
    sign_out: Arc<SignOutUseCase>,
    end_all: Arc<EndAllSessionsUseCase>,
    secrets: Arc<dyn Secrets>,
    keys: AccessTokenKeys,
}

pub fn router(context: &AuthContext) -> Router {
    let users = Arc::new(PostgresUserRepository::new(context.pool.clone()));
    let sessions = Arc::new(PostgresSessionRepository::new(context.pool.clone()));
    let memberships = Arc::new(PostgresMembershipRepository::new(context.pool.clone()));
    let state = SessionState {
        sign_in: Arc::new(SignInUseCase::new(
            users.clone(),
            Arc::new(PostgresTwoFactorRepository::new(context.pool.clone())),
            context.password_hasher.clone(),
            context.rate_limiter.clone(),
            context.config.limits.clone(),
            context.session_starter(),
        )),
        refresh: Arc::new(RefreshSessionUseCase::new(
            sessions.clone(),
            memberships.clone(),
            context.secrets.clone(),
        )),
        get_current_user: Arc::new(GetCurrentUserUseCase::new(users, memberships.clone())),
        list: Arc::new(ListSessionsUseCase::new(sessions.clone())),
        end: Arc::new(EndSessionUseCase::new(
            sessions.clone(),
            memberships.clone(),
        )),
        sign_out: Arc::new(SignOutUseCase::new(
            sessions.clone(),
            memberships.clone(),
            context.secrets.clone(),
        )),
        end_all: Arc::new(EndAllSessionsUseCase::new(sessions, memberships)),
        secrets: context.secrets.clone(),
        keys: context.config.access_token_keys.clone(),
    };
    Router::new()
        .route("/sign-in", post(sign_in))
        .route("/sign-out", post(sign_out))
        .route("/me", get(get_current_user))
        .route("/sessions", get(list_sessions).delete(end_all_sessions))
        .route("/sessions/refresh", post(refresh_session))
        .route("/sessions/{id}", delete(end_session))
        .with_state(state)
}

#[derive(Deserialize, ToSchema)]
struct SignInBody {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum SignInStatusDto {
    SignedIn,
    VerificationRequired,
    SecondStepRequired,
}

#[derive(Serialize, ToSchema)]
struct SignInDto {
    status: SignInStatusDto,
}

#[derive(Serialize, ToSchema)]
struct SignInResponseBody {
    data: SignInDto,
}

#[derive(Serialize, ToSchema)]
struct CurrentUserWorkspaceDto {
    id: Uuid,
    role: &'static str,
    permissions: Vec<String>,
}

#[derive(Serialize, ToSchema)]
struct CurrentUserDto {
    id: Uuid,
    name: String,
    email: String,
    phone: String,
    workspace: Option<CurrentUserWorkspaceDto>,
}

impl From<GetCurrentUserResponse> for CurrentUserDto {
    fn from(response: GetCurrentUserResponse) -> Self {
        let user = response.data;
        Self {
            id: user.id(),
            name: user.name().to_string(),
            email: user.email().address().to_string(),
            phone: user.phone().as_e164().to_string(),
            workspace: response.member.map(|member| CurrentUserWorkspaceDto {
                id: member.workspace_id(),
                role: member.role().as_str(),
                permissions: member.permissions(),
            }),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct CurrentUserResponseBody {
    data: CurrentUserDto,
}

#[derive(Serialize, ToSchema)]
struct SessionDto {
    id: Uuid,
    device: Option<String>,
    mobile: bool,
    current: bool,
    #[serde(with = "time::serde::rfc3339")]
    last_used_at: OffsetDateTime,
}

impl SessionDto {
    fn new(session: &Session, user: &SignedInUser) -> Self {
        Self {
            id: session.id(),
            device: session.device().name.clone(),
            mobile: session.device().mobile,
            current: session.id() == user.session_id,
            last_used_at: session.last_used_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SessionResponseBody {
    data: SessionDto,
}

#[derive(Serialize, ToSchema)]
struct SessionListResponseBody {
    data: Vec<SessionDto>,
    meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListSessionsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/sign-in",
    tag = "session",
    operation_id = "signIn",
    request_body = SignInBody,
    responses(
        (status = 200, description = "Signed in (access and refresh cookies), a sign-up still to be verified (sign-up cookie), or two-step verification pending (second-step cookie, 10 minutes)", body = SignInResponseBody),
        (status = 401, description = "Wrong e-mail or password", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Invalid e-mail", body = ErrorBody),
        (status = 429, description = "Too many failed attempts", body = ErrorBody),
    )
)]
async fn sign_in(
    State(state): State<SessionState>,
    client_ip: ClientIp,
    headers: HeaderMap,
    body: Result<Json<SignInBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let Json(body) = body?;
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let response = state
        .sign_in
        .handle(SignInRequest {
            email: body.email,
            password: body.password,
            ip_subject: client_ip.limit_subject(),
            user_agent: user_agent.to_string(),
        })
        .await?;
    let now = clock::now();
    let (cookies, status) = match response.data {
        SignInOutcome::SignedIn(started) => (
            session_cookies(
                &state.keys,
                &started.session,
                Some(&started.refresh_token),
                now,
            )?,
            SignInStatusDto::SignedIn,
        ),
        SignInOutcome::VerificationRequired { user_id } => {
            let flow = pending_flow::SIGN_UP;
            let token = flow.issue(state.secrets.as_ref(), user_id, now);
            let cookie = set_cookie(flow.cookie, &token, flow.lifetime)?;
            (
                AppendHeaders(vec![(header::SET_COOKIE, cookie)]),
                SignInStatusDto::VerificationRequired,
            )
        }
        SignInOutcome::SecondStepRequired { user } => {
            let flow = pending_flow::SECOND_STEP;
            let token = second_step::issue(state.secrets.as_ref(), &user, now);
            let cookie = set_cookie(flow.cookie, &token, flow.lifetime)?;
            (
                AppendHeaders(vec![(header::SET_COOKIE, cookie)]),
                SignInStatusDto::SecondStepRequired,
            )
        }
    };
    let body = SignInResponseBody {
        data: SignInDto { status },
    };
    Ok((cookies, Json(body)).into_response())
}

#[utoipa::path(
    post,
    path = "/sessions/refresh",
    tag = "session",
    operation_id = "refreshSession",
    responses(
        (status = 204, description = "New access cookie, and a new refresh cookie unless another tab has just refreshed"),
        (status = 401, description = "Session ended; both cookies are cleared", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
    )
)]
async fn refresh_session(
    State(state): State<SessionState>,
    headers: HeaderMap,
) -> Result<Response, UseCaseError> {
    let refreshed = match read_cookie(&headers, REFRESH_COOKIE) {
        Some(refresh_token) => {
            let refresh_token = refresh_token.to_string();
            state
                .refresh
                .handle(RefreshSessionRequest { refresh_token })
                .await
        }
        None => Err(UseCaseError::Unauthorized),
    };
    match refreshed {
        Ok(response) => {
            let cookies = session_cookies(
                &state.keys,
                &response.data,
                response.refresh_token.as_deref(),
                clock::now(),
            )?;
            Ok((cookies, StatusCode::NO_CONTENT).into_response())
        }
        Err(UseCaseError::Unauthorized) => {
            Ok((clear_session_cookies()?, UseCaseError::Unauthorized).into_response())
        }
        Err(error) => Err(error),
    }
}

#[utoipa::path(
    post,
    path = "/sign-out",
    tag = "session",
    operation_id = "signOut",
    responses(
        (status = 204, description = "Session of the access or refresh cookie ended, if any; cookies always cleared"),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
    )
)]
async fn sign_out(
    State(state): State<SessionState>,
    user: Option<Extension<SignedInUser>>,
    headers: HeaderMap,
) -> Result<Response, UseCaseError> {
    state
        .sign_out
        .handle(SignOutRequest {
            user: user.map(|Extension(user)| user),
            refresh_token: read_cookie(&headers, REFRESH_COOKIE).map(str::to_string),
        })
        .await?;
    Ok((clear_session_cookies()?, StatusCode::NO_CONTENT).into_response())
}

#[utoipa::path(
    get,
    path = "/me",
    tag = "session",
    operation_id = "getCurrentUser",
    responses(
        (status = 200, description = "Signed-in user; workspace is null until one exists", body = CurrentUserResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
    )
)]
async fn get_current_user(
    State(state): State<SessionState>,
    user: SignedInUser,
) -> Result<Json<CurrentUserResponseBody>, UseCaseError> {
    let response = state.get_current_user.handle(&user).await?;
    Ok(Json(CurrentUserResponseBody {
        data: response.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/sessions",
    tag = "session",
    operation_id = "listSessions",
    params(ListSessionsQuery),
    responses(
        (status = 200, description = "Active sessions, the current one first", body = SessionListResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_sessions(
    State(state): State<SessionState>,
    user: SignedInUser,
    query: Result<Query<ListSessionsQuery>, QueryRejection>,
) -> Result<Json<SessionListResponseBody>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(&user, ListSessionsRequest { page })
        .await?;
    Ok(Json(SessionListResponseBody {
        data: response
            .data
            .iter()
            .map(|session| SessionDto::new(session, &user))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    delete,
    path = "/sessions/{id}",
    tag = "session",
    operation_id = "endSession",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Session ended; cookies are cleared when it is the current one", body = SessionResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Already ended, or not a session of this user", body = ErrorBody),
    )
)]
async fn end_session(
    State(state): State<SessionState>,
    user: SignedInUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("session"))?;
    let response = state.end.handle(&user, EndSessionRequest { id }).await?;
    let body = SessionResponseBody {
        data: SessionDto::new(&response.data, &user),
    };
    if body.data.current {
        return Ok((clear_session_cookies()?, Json(body)).into_response());
    }
    Ok(Json(body).into_response())
}

#[utoipa::path(
    delete,
    path = "/sessions",
    tag = "session",
    operation_id = "endAllSessions",
    responses(
        (status = 204, description = "Every session ended, the current one included; cookies cleared"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
    )
)]
async fn end_all_sessions(
    State(state): State<SessionState>,
    user: SignedInUser,
) -> Result<Response, UseCaseError> {
    state.end_all.handle(&user).await?;
    Ok((clear_session_cookies()?, StatusCode::NO_CONTENT).into_response())
}
