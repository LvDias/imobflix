use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};

use super::only;
use crate::application::identity::IdentityCheck;
use crate::application::repositories::traits::platform_entry_repository::PlatformStanding;
use crate::application::usecases::platform::entry::enter::{
    EnterPlatformRequest, EnterPlatformUseCase,
};
use crate::application::usecases::platform::entry::get::GetPlatformEntryUseCase;
use crate::context::AuthContext;
use crate::infra::database::postgres_platform_entry_repository::PostgresPlatformEntryRepository;
use crate::infra::database::{PostgresTwoFactorRepository, PostgresUserRepository};
use crate::infra::http::client_ip::ClientIp;
use crate::infra::http::finish_even_if_disconnected;

#[derive(OpenApi)]
#[openapi(paths(get_platform_entry, enter_platform))]
pub struct ApiDoc;

#[derive(Clone)]
struct EntryState {
    get: Arc<GetPlatformEntryUseCase>,
    enter: Arc<EnterPlatformUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let state = EntryState {
        get: Arc::new(GetPlatformEntryUseCase {
            entries: Arc::new(PostgresPlatformEntryRepository::new(context.pool.clone())),
        }),
        enter: Arc::new(entering(context)),
    };
    Router::new()
        .route("/entry", only(get(get_platform_entry)))
        .route("/entries", only(post(enter_platform)))
        .with_state(state)
}

pub(super) fn entering(context: &AuthContext) -> EnterPlatformUseCase {
    let pool = &context.pool;
    EnterPlatformUseCase {
        entries: Arc::new(PostgresPlatformEntryRepository::new(pool.clone())),
        identity: IdentityCheck {
            user_repository: Arc::new(PostgresUserRepository::new(pool.clone())),
            two_factor_repository: Arc::new(PostgresTwoFactorRepository::new(pool.clone())),
            current_password: context.current_password_check(),
            codes: context.two_factor_codes(),
        },
    }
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

impl From<PlatformStanding> for PlatformEntryResponse {
    fn from(standing: PlatformStanding) -> Self {
        Self {
            data: PlatformEntryDto {
                has_two_factor: standing.has_two_factor,
                entered_until: standing.entered_until,
            },
        }
    }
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
async fn get_platform_entry(
    State(state): State<EntryState>,
    user: SignedInUser,
) -> Result<Json<PlatformEntryResponse>, UseCaseError> {
    Ok(Json(state.get.handle(&user).await?.data.into()))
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
async fn enter_platform(
    State(state): State<EntryState>,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<PlatformEntryBody>, JsonRejection>,
) -> Result<Json<PlatformEntryResponse>, UseCaseError> {
    let Json(body) = body?;
    let response = finish_even_if_disconnected(async move {
        let request = EnterPlatformRequest {
            password: body.password,
            code: body.code,
            ip_subject: client_ip.limit_subject(),
        };
        state.enter.handle(&user, request).await
    })
    .await?;
    Ok(Json(response.data.into()))
}
