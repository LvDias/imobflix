use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, PageMeta, PageRequest, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::usecases::person_event::list::{
    ListPersonEventsRequest, ListPersonEventsUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::entities::{PersonEvent, PersonEventKind};
use crate::infra::database::PostgresPersonEventRepository;

#[cfg(test)]
mod tests;

#[derive(OpenApi)]
#[openapi(paths(list_security_events))]
pub struct ApiDoc;

pub fn router(context: &AuthContext) -> Router {
    let repository = Arc::new(PostgresPersonEventRepository::new(context.pool.clone()));
    Router::new()
        .route("/me/security-events", get(list_security_events))
        .with_state(Arc::new(ListPersonEventsUseCase::new(repository)))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum SecurityEventKindDto {
    SessionStarted,
    SessionEnded,
    AllSessionsEnded,
    SessionEndedTokenReused,
    PasswordChanged,
    PasswordRecovered,
    TwoFactorEnabled,
    TwoFactorDisabled,
    RecoveryCodeUsed,
    EmailChanged,
    PhoneChanged,
    ProfileChanged,
    BankDetailsChanged,
    ProfileRevealed,
    MarketingConsentGranted,
    MarketingConsentWithdrawn,
    DataDownloaded,
    MorningEmailTurnedOn,
    MorningEmailTurnedOff,
}

impl From<PersonEventKind> for SecurityEventKindDto {
    fn from(kind: PersonEventKind) -> Self {
        match kind {
            PersonEventKind::SessionStarted => Self::SessionStarted,
            PersonEventKind::SessionEnded => Self::SessionEnded,
            PersonEventKind::AllSessionsEnded => Self::AllSessionsEnded,
            PersonEventKind::SessionEndedTokenReused => Self::SessionEndedTokenReused,
            PersonEventKind::PasswordChanged => Self::PasswordChanged,
            PersonEventKind::PasswordRecovered => Self::PasswordRecovered,
            PersonEventKind::TwoFactorEnabled => Self::TwoFactorEnabled,
            PersonEventKind::TwoFactorDisabled => Self::TwoFactorDisabled,
            PersonEventKind::RecoveryCodeUsed => Self::RecoveryCodeUsed,
            PersonEventKind::EmailChanged => Self::EmailChanged,
            PersonEventKind::PhoneChanged => Self::PhoneChanged,
            PersonEventKind::ProfileChanged => Self::ProfileChanged,
            PersonEventKind::BankDetailsChanged => Self::BankDetailsChanged,
            PersonEventKind::ProfileRevealed => Self::ProfileRevealed,
            PersonEventKind::MarketingConsentGranted => Self::MarketingConsentGranted,
            PersonEventKind::MarketingConsentWithdrawn => Self::MarketingConsentWithdrawn,
            PersonEventKind::DataDownloaded => Self::DataDownloaded,
            PersonEventKind::MorningEmailTurnedOn => Self::MorningEmailTurnedOn,
            PersonEventKind::MorningEmailTurnedOff => Self::MorningEmailTurnedOff,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SecurityEventDto {
    id: Uuid,
    event: SecurityEventKindDto,
    channel: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
    is_current_session: bool,
}

impl SecurityEventDto {
    fn new(event: PersonEvent, user: &SignedInUser) -> Self {
        Self {
            id: event.id,
            event: event.kind.into(),
            channel: event.channel.as_str(),
            occurred_at: event.occurred_at,
            is_current_session: event.session_id == Some(user.session_id),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SecurityEventListResponseBody {
    data: Vec<SecurityEventDto>,
    meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListSecurityEventsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/me/security-events",
    tag = "session",
    operation_id = "listSecurityEvents",
    params(ListSecurityEventsQuery),
    responses(
        (status = 200, description = "What happened to the login of the caller, newest first: only the caller sees it, whatever the active account, and it holds no values. channel is web, or system when nobody asked for it", body = SecurityEventListResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_security_events(
    State(use_case): State<Arc<ListPersonEventsUseCase>>,
    user: SignedInUser,
    query: Result<Query<ListSecurityEventsQuery>, QueryRejection>,
) -> Result<Json<SecurityEventListResponseBody>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = use_case
        .handle(&user, ListPersonEventsRequest { page })
        .await?;
    Ok(Json(SecurityEventListResponseBody {
        data: response
            .data
            .into_iter()
            .map(|event| SecurityEventDto::new(event, &user))
            .collect(),
        meta: response.meta,
    }))
}
