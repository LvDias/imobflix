use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, SignedInUser, UseCaseError, clock};
use time::Duration;
use utoipa::{OpenApi, ToSchema};

use crate::application::pending_flow::SECOND_STEP;
use crate::application::usecases::two_factor::confirm::{
    ConfirmTwoFactorRequest, ConfirmTwoFactorUseCase,
};
use crate::application::usecases::two_factor::disable::{
    DisableTwoFactorRequest, DisableTwoFactorUseCase,
};
use crate::application::usecases::two_factor::get::{GetTwoFactorUseCase, TwoFactorStatus};
use crate::application::usecases::two_factor::start::{
    StartTwoFactorRequest, StartTwoFactorUseCase,
};
use crate::application::usecases::two_factor::verify_second_step::{
    VerifySecondStepRequest, VerifySecondStepUseCase,
};
use crate::context::AuthContext;
use crate::infra::crypto::AccessTokenKeys;
use crate::infra::database::{
    PostgresMembershipRepository, PostgresTwoFactorRepository, PostgresUserRepository,
};
use crate::infra::http::client_ip::ClientIp;
use crate::infra::http::cookies::{read_cookie, set_cookie};
use crate::infra::http::finish_even_if_disconnected;
use crate::infra::http::session_cookies::session_cookies;

#[cfg(test)]
mod tests;

#[derive(OpenApi)]
#[openapi(paths(
    get_two_factor,
    start_two_factor,
    confirm_two_factor,
    disable_two_factor,
    verify_second_step
))]
pub struct ApiDoc;

#[derive(Clone)]
struct TwoFactorState {
    get: Arc<GetTwoFactorUseCase>,
    start: Arc<StartTwoFactorUseCase>,
    confirm: Arc<ConfirmTwoFactorUseCase>,
    disable: Arc<DisableTwoFactorUseCase>,
    verify_second_step: Arc<VerifySecondStepUseCase>,
    keys: AccessTokenKeys,
}

pub fn router(context: &AuthContext) -> Router {
    let users = Arc::new(PostgresUserRepository::new(context.pool.clone()));
    let two_factors = Arc::new(PostgresTwoFactorRepository::new(context.pool.clone()));
    let memberships = Arc::new(PostgresMembershipRepository::new(context.pool.clone()));
    let codes = context.two_factor_codes();
    let state = TwoFactorState {
        get: Arc::new(GetTwoFactorUseCase::new(two_factors.clone())),
        start: Arc::new(StartTwoFactorUseCase::new(
            users.clone(),
            two_factors.clone(),
            context.current_password_check(),
            codes.clone(),
        )),
        confirm: Arc::new(ConfirmTwoFactorUseCase::new(
            users.clone(),
            two_factors.clone(),
            memberships.clone(),
            codes.clone(),
        )),
        disable: Arc::new(DisableTwoFactorUseCase::new(
            users.clone(),
            two_factors.clone(),
            memberships.clone(),
            context.current_password_check(),
            codes.clone(),
        )),
        verify_second_step: Arc::new(VerifySecondStepUseCase::new(
            users,
            two_factors,
            memberships,
            context.secrets.clone(),
            codes,
            context.session_starter(),
        )),
        keys: context.config.access_token_keys.clone(),
    };
    Router::new()
        .route("/two-factor", get(get_two_factor).post(start_two_factor))
        .route("/two-factor/confirm", post(confirm_two_factor))
        .route("/two-factor/disable", post(disable_two_factor))
        .route("/sign-in/second-step", post(verify_second_step))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
struct TwoFactorDto {
    enabled: bool,
    recovery_codes_left: u64,
}

#[derive(Serialize, ToSchema)]
struct TwoFactorResponseBody {
    data: TwoFactorDto,
}

impl From<TwoFactorStatus> for TwoFactorResponseBody {
    fn from(status: TwoFactorStatus) -> Self {
        Self {
            data: TwoFactorDto {
                enabled: status.enabled,
                recovery_codes_left: status.recovery_codes_left,
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
struct StartTwoFactorBody {
    #[serde(default)]
    current_password: String,
}

#[derive(Serialize, ToSchema)]
struct TwoFactorSetupDto {
    secret: String,
    otpauth_uri: String,
}

#[derive(Serialize, ToSchema)]
struct TwoFactorSetupResponseBody {
    data: TwoFactorSetupDto,
}

#[derive(Deserialize, ToSchema)]
struct TwoFactorCodeBody {
    #[serde(default)]
    code: String,
}

#[derive(Serialize, ToSchema)]
struct RecoveryCodesDto {
    recovery_codes: Vec<String>,
}

#[derive(Serialize, ToSchema)]
struct RecoveryCodesResponseBody {
    data: RecoveryCodesDto,
}

#[derive(Deserialize, ToSchema)]
struct DisableTwoFactorBody {
    #[serde(default)]
    current_password: String,
    #[serde(default)]
    code: String,
}

#[derive(Serialize, ToSchema)]
struct SecondStepDto {
    recovery_codes_left: Option<u64>,
}

#[derive(Serialize, ToSchema)]
struct SecondStepResponseBody {
    data: SecondStepDto,
}

#[utoipa::path(
    get,
    path = "/two-factor",
    tag = "two_factor",
    operation_id = "getTwoFactor",
    responses(
        (status = 200, description = "Whether two-step verification is on, and how many recovery codes are left (0 when off)", body = TwoFactorResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
    )
)]
async fn get_two_factor(
    State(state): State<TwoFactorState>,
    user: SignedInUser,
) -> Result<Json<TwoFactorResponseBody>, UseCaseError> {
    Ok(Json(state.get.handle(&user).await?.data.into()))
}

#[utoipa::path(
    post,
    path = "/two-factor",
    tag = "two_factor",
    operation_id = "startTwoFactor",
    request_body = StartTwoFactorBody,
    responses(
        (status = 200, description = "New secret, still off until confirmed; replaces an unfinished setup", body = TwoFactorSetupResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 409, description = "Already on", body = ErrorBody),
        (status = 422, description = "Wrong password (field current_password)", body = ErrorBody),
        (status = 429, description = "Too many wrong passwords", body = ErrorBody),
    )
)]
async fn start_two_factor(
    State(state): State<TwoFactorState>,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<StartTwoFactorBody>, JsonRejection>,
) -> Result<Json<TwoFactorSetupResponseBody>, UseCaseError> {
    let Json(body) = body?;
    let setup = state
        .start
        .handle(
            &user,
            StartTwoFactorRequest {
                current_password: body.current_password,
                ip_subject: client_ip.limit_subject(),
            },
        )
        .await?
        .data;
    Ok(Json(TwoFactorSetupResponseBody {
        data: TwoFactorSetupDto {
            secret: setup.secret,
            otpauth_uri: setup.otpauth_uri,
        },
    }))
}

#[utoipa::path(
    post,
    path = "/two-factor/confirm",
    tag = "two_factor",
    operation_id = "confirmTwoFactor",
    request_body = TwoFactorCodeBody,
    responses(
        (status = 200, description = "On; the only answer that ever carries the recovery codes", body = RecoveryCodesResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 409, description = "No setup in progress, or already on", body = ErrorBody),
        (status = 422, description = "Wrong code (field code, code_invalid)", body = ErrorBody),
        (status = 429, description = "Too many wrong codes", body = ErrorBody),
    )
)]
async fn confirm_two_factor(
    State(state): State<TwoFactorState>,
    user: SignedInUser,
    body: Result<Json<TwoFactorCodeBody>, JsonRejection>,
) -> Result<Json<RecoveryCodesResponseBody>, UseCaseError> {
    let Json(body) = body?;
    let response = finish_even_if_disconnected(async move {
        state
            .confirm
            .handle(&user, ConfirmTwoFactorRequest { code: body.code })
            .await
    })
    .await?;
    Ok(Json(RecoveryCodesResponseBody {
        data: RecoveryCodesDto {
            recovery_codes: response.data,
        },
    }))
}

#[utoipa::path(
    post,
    path = "/two-factor/disable",
    tag = "two_factor",
    operation_id = "disableTwoFactor",
    request_body = DisableTwoFactorBody,
    responses(
        (status = 200, description = "Off; the secret and the recovery codes are deleted", body = TwoFactorResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 409, description = "Already off", body = ErrorBody),
        (status = 422, description = "Wrong password or code, without saying which (field null)", body = ErrorBody),
        (status = 429, description = "Too many wrong attempts", body = ErrorBody),
    )
)]
async fn disable_two_factor(
    State(state): State<TwoFactorState>,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<DisableTwoFactorBody>, JsonRejection>,
) -> Result<Json<TwoFactorResponseBody>, UseCaseError> {
    let Json(body) = body?;
    let response = finish_even_if_disconnected(async move {
        let request = DisableTwoFactorRequest {
            current_password: body.current_password,
            code: body.code,
            ip_subject: client_ip.limit_subject(),
        };
        state.disable.handle(&user, request).await
    })
    .await?;
    Ok(Json(response.data.into()))
}

#[utoipa::path(
    post,
    path = "/sign-in/second-step",
    tag = "two_factor",
    operation_id = "verifySecondStep",
    request_body = TwoFactorCodeBody,
    responses(
        (status = 200, description = "Signed in with an app or recovery code (access and refresh cookies); recovery_codes_left is null for an app code", body = SecondStepResponseBody),
        (status = 401, description = "Password step missing or expired, or the password changed; the second-step cookie is cleared", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Wrong or already used code (field code, code_invalid)", body = ErrorBody),
        (status = 429, description = "Too many wrong codes, app and recovery together", body = ErrorBody),
    )
)]
async fn verify_second_step(
    State(state): State<TwoFactorState>,
    headers: HeaderMap,
    body: Result<Json<TwoFactorCodeBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let Json(body) = body?;
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let request = VerifySecondStepRequest {
        token: read_cookie(&headers, SECOND_STEP.cookie)
            .unwrap_or_default()
            .to_string(),
        code: body.code,
        user_agent: user_agent.to_string(),
    };
    let keys = state.keys.clone();
    let verified =
        finish_even_if_disconnected(async move { state.verify_second_step.handle(request).await })
            .await;
    let clear_second_step = AppendHeaders([(
        header::SET_COOKIE,
        set_cookie(SECOND_STEP.cookie, "", Duration::ZERO)?,
    )]);
    let response = match verified {
        Ok(response) => response,
        Err(UseCaseError::Unauthorized) => {
            return Ok((clear_second_step, UseCaseError::Unauthorized).into_response());
        }
        Err(error) => return Err(error),
    };
    let cookies = session_cookies(
        &keys,
        &response.data.session,
        Some(&response.data.refresh_token),
        clock::now(),
    )?;
    let body = SecondStepResponseBody {
        data: SecondStepDto {
            recovery_codes_left: response.recovery_codes_left,
        },
    };
    Ok((cookies, clear_second_step, Json(body)).into_response())
}
