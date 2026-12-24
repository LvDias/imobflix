use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, SignedInUser, UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use super::client_ip::ClientIp;
use super::cookies::{read_cookie, set_cookie};
use super::invitation;
use super::protection::TermsOutdated;
use super::session_cookies::session_cookies;
use crate::application::pending_flow::SIGN_UP;
use crate::application::ports::Secrets;
use crate::application::repositories::traits::UserRepository;
use crate::application::usecases::marketing_consent::get::GetMarketingConsentUseCase;
use crate::application::usecases::marketing_consent::update::{
    UpdateMarketingConsentRequest, UpdateMarketingConsentUseCase,
};
use crate::application::usecases::sign_up::change_phone::{
    ChangeSignUpPhoneRequest, ChangeSignUpPhoneUseCase,
};
use crate::application::usecases::sign_up::code_delivery::CodeFlow;
use crate::application::usecases::sign_up::confirm::{
    ConfirmChannelRequest, ConfirmChannelUseCase,
};
use crate::application::usecases::sign_up::get::{GetSignUpRequest, GetSignUpUseCase};
use crate::application::usecases::sign_up::register::{
    RegisterSignUpRequest, RegisterSignUpUseCase,
};
use crate::application::usecases::sign_up::resend_code::{ResendCodeRequest, ResendCodeUseCase};
use crate::application::usecases::sign_up::{ChannelState, ChannelStatus, Verification};
use crate::context::AuthContext;
use crate::enterprise::entities::{MarketingConsent, ResendBlock};
use crate::enterprise::value_objects::ContactChannel;
use crate::infra::crypto::AccessTokenKeys;
use crate::infra::database::{PostgresSignUpRepository, PostgresUserRepository};

#[cfg(test)]
mod tests;

#[derive(OpenApi)]
#[openapi(paths(
    get_sign_up_availability,
    create_sign_up,
    get_sign_up,
    resend_sign_up_code,
    confirm_sign_up_channel,
    change_sign_up_phone,
    get_marketing_consent,
    update_marketing_consent
))]
pub struct ApiDoc;

struct UseCases {
    secrets: Arc<dyn Secrets>,
    access_token_keys: AccessTokenKeys,
    users: PostgresUserRepository,
    is_open: bool,
    register: RegisterSignUpUseCase,
    get: GetSignUpUseCase,
    resend: ResendCodeUseCase,
    confirm: ConfirmChannelUseCase,
    change_phone: ChangeSignUpPhoneUseCase,
    get_consent: GetMarketingConsentUseCase,
    update_consent: UpdateMarketingConsentUseCase,
}

pub fn router(context: &AuthContext) -> Router {
    let sign_up_repository = Arc::new(PostgresSignUpRepository::new(context.pool.clone()));
    let delivery = Arc::new(context.code_delivery(CodeFlow::SignUp));
    let is_open = context.config.sign_up_open;
    let mut register =
        RegisterSignUpUseCase::new(
            delivery.clone(),
            context.password_hasher.clone(),
            context.config.terms.clone(),
        );
    if !is_open {
        register = register.only_invited(invitation::open_use_case(context));
    }
    let use_cases = Arc::new(UseCases {
        secrets: context.secrets.clone(),
        access_token_keys: context.config.access_token_keys.clone(),
        users: PostgresUserRepository::new(context.pool.clone()),
        is_open,
        register,
        get: GetSignUpUseCase::new(delivery.clone()),
        resend: ResendCodeUseCase::new(delivery.clone()),
        confirm: ConfirmChannelUseCase::new(delivery.clone(), context.session_starter()),
        change_phone: ChangeSignUpPhoneUseCase::new(delivery),
        get_consent: GetMarketingConsentUseCase::new(sign_up_repository.clone()),
        update_consent: UpdateMarketingConsentUseCase::new(sign_up_repository),
    });
    Router::new()
        .route(
            "/sign-ups",
            get(get_sign_up_availability).post(create_sign_up),
        )
        .route("/sign-ups/current", get(get_sign_up))
        .route("/sign-ups/current/phone", put(change_sign_up_phone))
        .route(
            "/sign-ups/current/{channel}/codes",
            post(resend_sign_up_code),
        )
        .route(
            "/sign-ups/current/{channel}/confirm",
            post(confirm_sign_up_channel),
        )
        .route(
            "/marketing-consent",
            get(get_marketing_consent).put(update_marketing_consent),
        )
        .with_state(use_cases)
}

#[derive(Deserialize, ToSchema)]
struct CreateSignUpBody {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    terms: bool,
    #[serde(default)]
    #[schema(example = "0.1", required = true)]
    terms_version: String,
    #[serde(default)]
    marketing_consent: bool,
    #[serde(default)]
    #[schema(example = "0.1")]
    marketing_consent_version: String,
}

#[derive(Deserialize, ToSchema)]
struct ConfirmChannelBody {
    #[serde(default)]
    #[schema(example = "123456")]
    code: String,
}

#[derive(Deserialize, ToSchema)]
struct ChangePhoneBody {
    #[serde(default)]
    phone: String,
}

#[derive(Deserialize, ToSchema)]
struct MarketingConsentBody {
    granted: bool,
    #[serde(default)]
    #[schema(example = "0.1", required = true)]
    version: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ChannelStateDto {
    CodeSent,
    CodeExpired,
    CodeBlocked,
    SendFailed,
    InUse,
    Confirmed,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ResendBlockDto {
    DailyLimitReached,
    SendingUnavailable,
}

#[derive(Serialize, ToSchema)]
struct ChannelStatusDto {
    state: ChannelStateDto,
    address: String,
    #[serde(with = "time::serde::rfc3339::option")]
    code_expires_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    resend_available_at: Option<OffsetDateTime>,
    resend_block: Option<ResendBlockDto>,
}

#[derive(Serialize, ToSchema)]
struct SignUpAvailabilityDto {
    open: bool,
}

#[derive(Serialize, ToSchema)]
struct SignUpAvailabilityResponse {
    data: SignUpAvailabilityDto,
}

#[derive(Serialize, ToSchema)]
struct SignUpDto {
    email: ChannelStatusDto,
    phone: ChannelStatusDto,
    completed: bool,
}

#[derive(Serialize, ToSchema)]
struct SignUpResponse {
    data: SignUpDto,
}

#[derive(Serialize, ToSchema)]
struct MarketingConsentDto {
    granted: bool,
    version: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    granted_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
struct MarketingConsentResponse {
    data: MarketingConsentDto,
}

impl From<ChannelStatus> for ChannelStatusDto {
    fn from(status: ChannelStatus) -> Self {
        Self {
            state: match status.state {
                ChannelState::CodeSent => ChannelStateDto::CodeSent,
                ChannelState::CodeExpired => ChannelStateDto::CodeExpired,
                ChannelState::CodeBlocked => ChannelStateDto::CodeBlocked,
                ChannelState::SendFailed => ChannelStateDto::SendFailed,
                ChannelState::InUse => ChannelStateDto::InUse,
                ChannelState::Confirmed => ChannelStateDto::Confirmed,
            },
            address: status.address,
            code_expires_at: status.code_expires_at,
            resend_available_at: status.resend_at,
            resend_block: status.resend_block.map(|block| match block {
                ResendBlock::DailyLimitReached => ResendBlockDto::DailyLimitReached,
                ResendBlock::SendingUnavailable => ResendBlockDto::SendingUnavailable,
            }),
        }
    }
}

impl From<Verification> for Json<SignUpResponse> {
    fn from(verification: Verification) -> Self {
        Json(SignUpResponse {
            data: SignUpDto {
                email: verification.email.into(),
                phone: verification.phone.into(),
                completed: verification.is_completed,
            },
        })
    }
}

impl From<Option<MarketingConsent>> for MarketingConsentDto {
    fn from(consent: Option<MarketingConsent>) -> Self {
        Self {
            granted: consent.is_some(),
            granted_at: consent.as_ref().map(|consent| consent.granted_at),
            version: consent.map(|consent| consent.version),
        }
    }
}

impl UseCases {
    async fn sign_up_in_progress(&self, headers: &HeaderMap) -> Result<Uuid, UseCaseError> {
        let secrets = self.secrets.as_ref();
        let token = read_cookie(headers, SIGN_UP.cookie).ok_or(UseCaseError::Unauthorized)?;
        let user_id = SIGN_UP.read(secrets, token, clock::now())?;
        let user = self.users.find_by_id(user_id).await?;
        user.filter(|user| SIGN_UP.is_bound_to(secrets, token, user))
            .map(|user| user.id())
            .ok_or(UseCaseError::Unauthorized)
    }
}

#[utoipa::path(
    get,
    path = "/sign-ups",
    tag = "auth",
    operation_id = "getSignUpAvailability",
    responses(
        (status = 200, description = "Whether anyone may sign up; when false, only whoever opened an invitation in this browser", body = SignUpAvailabilityResponse),
    )
)]
async fn get_sign_up_availability(
    State(use_cases): State<Arc<UseCases>>,
) -> Json<SignUpAvailabilityResponse> {
    Json(SignUpAvailabilityResponse {
        data: SignUpAvailabilityDto {
            open: use_cases.is_open,
        },
    })
}

#[utoipa::path(
    post,
    path = "/sign-ups",
    tag = "auth",
    operation_id = "createSignUp",
    request_body = CreateSignUpBody,
    responses(
        (status = 201, description = "Verification step opened, the same for a new or an already used e-mail or phone; sets the sign-up cookie", body = SignUpResponse),
        (status = 403, description = "Not from the same origin, or sign_up_closed: it needs an invitation opened in this browser", body = ErrorBody),
        (status = 422, description = "Invalid field", body = ErrorBody),
        (status = 429, description = "rate_limited or daily_limit_reached, with Retry-After", body = ErrorBody),
    )
)]
async fn create_sign_up(
    State(use_cases): State<Arc<UseCases>>,
    client_ip: ClientIp,
    headers: HeaderMap,
    body: Result<Json<CreateSignUpBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let Json(body) = body?;
    let response = use_cases
        .register
        .handle(RegisterSignUpRequest {
            name: body.name,
            email: body.email,
            phone: body.phone,
            password: body.password,
            terms: body.terms,
            terms_version: body.terms_version,
            marketing_consent: body.marketing_consent,
            marketing_consent_version: body.marketing_consent_version,
            ip: client_ip.limit_subject(),
            invitation: invitation::remembered_token(&headers),
        })
        .await?;
    let user = use_cases.users.find_by_id(response.user_id).await?;
    let user = user.ok_or(UseCaseError::NotFound("user"))?;
    let token = SIGN_UP.issue(use_cases.secrets.as_ref(), &user, clock::now());
    let cookie = set_cookie(SIGN_UP.cookie, &token, SIGN_UP.lifetime)?;
    let body: Json<SignUpResponse> = response.data.into();
    Ok((StatusCode::CREATED, [(header::SET_COOKIE, cookie)], body).into_response())
}

#[utoipa::path(
    get,
    path = "/sign-ups/current",
    tag = "auth",
    operation_id = "getSignUp",
    responses(
        (status = 200, description = "State of each channel", body = SignUpResponse),
        (status = 401, description = "No sign-up in progress in this browser", body = ErrorBody),
    )
)]
async fn get_sign_up(
    State(use_cases): State<Arc<UseCases>>,
    headers: HeaderMap,
) -> Result<Json<SignUpResponse>, UseCaseError> {
    let user_id = use_cases.sign_up_in_progress(&headers).await?;
    let response = use_cases.get.handle(GetSignUpRequest { user_id }).await?;
    Ok(response.data.into())
}

#[utoipa::path(
    post,
    path = "/sign-ups/current/{channel}/codes",
    tag = "auth",
    operation_id = "resendSignUpCode",
    params(("channel" = String, Path, description = "email or phone")),
    responses(
        (status = 200, description = "New code accepted for sending; the previous one no longer works", body = SignUpResponse),
        (status = 401, description = "No sign-up in progress in this browser", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Unknown channel", body = ErrorBody),
        (status = 409, description = "Channel already confirmed", body = ErrorBody),
        (status = 429, description = "rate_limited, daily_limit_reached or sending_unavailable, with Retry-After", body = ErrorBody),
        (status = 502, description = "The provider refused the send; it can be asked again at once", body = ErrorBody),
    )
)]
async fn resend_sign_up_code(
    State(use_cases): State<Arc<UseCases>>,
    client_ip: ClientIp,
    Path(channel): Path<String>,
    headers: HeaderMap,
) -> Result<Json<SignUpResponse>, UseCaseError> {
    let channel = ContactChannel::parse(&channel)?;
    let user_id = use_cases.sign_up_in_progress(&headers).await?;
    let response = use_cases
        .resend
        .handle(ResendCodeRequest {
            user_id,
            channel,
            ip: client_ip.limit_subject(),
        })
        .await?;
    Ok(response.data.into())
}

#[utoipa::path(
    post,
    path = "/sign-ups/current/{channel}/confirm",
    tag = "auth",
    operation_id = "confirmSignUpChannel",
    params(("channel" = String, Path, description = "email or phone")),
    request_body = ConfirmChannelBody,
    responses(
        (status = 200, description = "Channel confirmed; when completed is true the sign-up cookie is removed and the person is signed in (access and refresh cookies)", body = SignUpResponse),
        (status = 401, description = "No sign-up in progress in this browser", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Unknown channel", body = ErrorBody),
        (status = 409, description = "Channel already confirmed", body = ErrorBody),
        (status = 422, description = "On code: code_invalid, code_expired or code_blocked. On phone: the number belongs to another login", body = ErrorBody),
    )
)]
async fn confirm_sign_up_channel(
    State(use_cases): State<Arc<UseCases>>,
    Path(channel): Path<String>,
    headers: HeaderMap,
    body: Result<Json<ConfirmChannelBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let channel = ContactChannel::parse(&channel)?;
    let user_id = use_cases.sign_up_in_progress(&headers).await?;
    let Json(body) = body?;
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let response = use_cases
        .confirm
        .handle(ConfirmChannelRequest {
            user_id,
            channel,
            code: body.code,
            user_agent: user_agent.to_string(),
        })
        .await?;
    let body: Json<SignUpResponse> = response.data.into();
    let Some(started) = response.session else {
        return Ok(body.into_response());
    };
    let sign_up_removed = set_cookie(SIGN_UP.cookie, "", Duration::ZERO)?;
    let signed_in = session_cookies(
        &use_cases.access_token_keys,
        &started.session,
        Some(&started.refresh_token),
        clock::now(),
    )?;
    Ok(([(header::SET_COOKIE, sign_up_removed)], signed_in, body).into_response())
}

#[utoipa::path(
    put,
    path = "/sign-ups/current/phone",
    tag = "auth",
    operation_id = "changeSignUpPhone",
    request_body = ChangePhoneBody,
    responses(
        (status = 200, description = "Phone replaced and code accepted for sending", body = SignUpResponse),
        (status = 401, description = "No sign-up in progress in this browser", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 409, description = "Phone already confirmed", body = ErrorBody),
        (status = 422, description = "Invalid phone", body = ErrorBody),
        (status = 429, description = "rate_limited or daily_limit_reached: nothing changed. sending_unavailable: the phone was replaced but no code was sent", body = ErrorBody),
        (status = 502, description = "The phone was replaced but the provider refused the send", body = ErrorBody),
    )
)]
async fn change_sign_up_phone(
    State(use_cases): State<Arc<UseCases>>,
    client_ip: ClientIp,
    headers: HeaderMap,
    body: Result<Json<ChangePhoneBody>, JsonRejection>,
) -> Result<Json<SignUpResponse>, UseCaseError> {
    let user_id = use_cases.sign_up_in_progress(&headers).await?;
    let Json(body) = body?;
    let response = use_cases
        .change_phone
        .handle(ChangeSignUpPhoneRequest {
            user_id,
            phone: body.phone,
            ip: client_ip.limit_subject(),
        })
        .await?;
    Ok(response.data.into())
}

#[utoipa::path(
    get,
    path = "/marketing-consent",
    tag = "auth",
    operation_id = "getMarketingConsent",
    responses(
        (status = 200, description = "Current marketing consent of the signed-in user", body = MarketingConsentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
    )
)]
async fn get_marketing_consent(
    State(use_cases): State<Arc<UseCases>>,
    user: SignedInUser,
) -> Result<Json<MarketingConsentResponse>, UseCaseError> {
    let response = use_cases.get_consent.handle(&user).await?;
    Ok(Json(MarketingConsentResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    put,
    path = "/marketing-consent",
    tag = "auth",
    operation_id = "updateMarketingConsent",
    request_body = MarketingConsentBody,
    responses(
        (status = 200, description = "Consent granted or revoked", body = MarketingConsentResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin, or granting while a version of the terms has to be accepted (terms_outdated); withdrawing always works", body = ErrorBody),
        (status = 422, description = "Invalid field, or granting an outdated text (field marketing_consent)", body = ErrorBody),
    )
)]
async fn update_marketing_consent(
    State(use_cases): State<Arc<UseCases>>,
    user: SignedInUser,
    outdated: Option<Extension<TermsOutdated>>,
    body: Result<Json<MarketingConsentBody>, JsonRejection>,
) -> Result<Json<MarketingConsentResponse>, UseCaseError> {
    let Json(body) = body?;
    if body.granted && outdated.is_some() {
        return Err(UseCaseError::TermsOutdated);
    }
    let response = use_cases
        .update_consent
        .handle(
            &user,
            UpdateMarketingConsentRequest {
                granted: body.granted,
                version: body.version,
            },
        )
        .await?;
    Ok(Json(MarketingConsentResponse {
        data: response.data.into(),
    }))
}
