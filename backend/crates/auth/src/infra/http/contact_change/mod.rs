use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::routing::{post, put};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};

use super::client_ip::ClientIp;
use crate::application::usecases::contact_change::confirm::{
    ConfirmContactChangeRequest, ConfirmContactChangeUseCase,
};
use crate::application::usecases::contact_change::resend_code::{
    ResendContactCodeRequest, ResendContactCodeUseCase,
};
use crate::application::usecases::contact_change::send_notice::{
    SendContactNoticeRequest, SendContactNoticeUseCase,
};
use crate::application::usecases::contact_change::start::{
    StartContactChangeRequest, StartContactChangeUseCase,
};
use crate::application::usecases::contact_change::{ChangedContact, PendingContactChange};
use crate::application::usecases::sign_up::code_delivery::CodeFlow;
use crate::context::AuthContext;
use crate::enterprise::value_objects::ContactChannel;
use crate::infra::database::PostgresContactChangeRepository;

#[cfg(test)]
mod tests;

#[derive(OpenApi)]
#[openapi(paths(
    start_email_change,
    start_phone_change,
    resend_contact_change_code,
    confirm_contact_change
))]
pub struct ApiDoc;

struct UseCases {
    start: StartContactChangeUseCase,
    resend: ResendContactCodeUseCase,
    confirm: ConfirmContactChangeUseCase,
    send_notice: SendContactNoticeUseCase,
}

pub fn router(context: &AuthContext) -> Router {
    let contact_changes = Arc::new(PostgresContactChangeRepository::new(context.pool.clone()));
    let delivery = Arc::new(context.code_delivery(CodeFlow::ContactChange));
    let use_cases = Arc::new(UseCases {
        start: StartContactChangeUseCase {
            contact_change_repository: contact_changes.clone(),
            current_password: context.current_password_check(),
            delivery: delivery.clone(),
        },
        resend: ResendContactCodeUseCase {
            contact_change_repository: contact_changes.clone(),
            delivery: delivery.clone(),
        },
        confirm: ConfirmContactChangeUseCase {
            contact_change_repository: contact_changes,
            delivery,
        },
        send_notice: SendContactNoticeUseCase {
            email_gateway: context.email_gateway.clone(),
        },
    });
    Router::new()
        .route("/contact-changes/email", put(start_email_change))
        .route("/contact-changes/phone", put(start_phone_change))
        .route(
            "/contact-changes/{channel}/codes",
            post(resend_contact_change_code),
        )
        .route(
            "/contact-changes/{channel}/confirm",
            post(confirm_contact_change),
        )
        .with_state(use_cases)
}

#[derive(Deserialize, ToSchema)]
struct StartEmailChangeBody {
    #[serde(default)]
    email: String,
    #[serde(default)]
    current_password: String,
}

#[derive(Deserialize, ToSchema)]
struct StartPhoneChangeBody {
    #[serde(default)]
    phone: String,
    #[serde(default)]
    current_password: String,
}

#[derive(Deserialize, ToSchema)]
struct ConfirmContactChangeBody {
    #[serde(default)]
    #[schema(example = "123456")]
    code: String,
}

#[derive(Serialize, ToSchema)]
struct PendingContactChangeDto {
    address: String,
    #[serde(with = "time::serde::rfc3339::option")]
    code_expires_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    resend_available_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
struct PendingContactChangeResponse {
    data: PendingContactChangeDto,
}

#[derive(Serialize, ToSchema)]
struct ContactsDto {
    email: String,
    phone: String,
}

#[derive(Serialize, ToSchema)]
struct ContactsResponse {
    data: ContactsDto,
}

impl From<PendingContactChange> for Json<PendingContactChangeResponse> {
    fn from(pending: PendingContactChange) -> Self {
        Json(PendingContactChangeResponse {
            data: PendingContactChangeDto {
                address: pending.address,
                code_expires_at: pending.code_expires_at,
                resend_available_at: pending.resend_at,
            },
        })
    }
}

fn notify(use_cases: Arc<UseCases>, changed: ChangedContact) {
    tokio::spawn(async move {
        let sent = use_cases
            .send_notice
            .handle(SendContactNoticeRequest { changed })
            .await;
        if let Err(error) = sent {
            tracing::error!(%error, "contact change notice was not sent");
        }
    });
}

#[utoipa::path(
    put,
    path = "/contact-changes/email",
    tag = "auth",
    operation_id = "startEmailChange",
    request_body = StartEmailChangeBody,
    responses(
        (status = 200, description = "Code accepted for sending, the same for an e-mail that has another login; the current e-mail stays valid until the code is confirmed", body = PendingContactChangeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Invalid, disposable or current e-mail (field email) or wrong password (field current_password)", body = ErrorBody),
        (status = 429, description = "rate_limited or daily_limit_reached, with Retry-After", body = ErrorBody),
        (status = 502, description = "The provider refused the send; the code can be asked again at once", body = ErrorBody),
    )
)]
async fn start_email_change(
    State(use_cases): State<Arc<UseCases>>,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<StartEmailChangeBody>, JsonRejection>,
) -> Result<Json<PendingContactChangeResponse>, UseCaseError> {
    let Json(body) = body?;
    let response = use_cases
        .start
        .handle(
            &user,
            StartContactChangeRequest {
                channel: ContactChannel::Email,
                address: body.email,
                current_password: body.current_password,
                ip: client_ip.limit_subject(),
            },
        )
        .await?;
    Ok(response.data.into())
}

#[utoipa::path(
    put,
    path = "/contact-changes/phone",
    tag = "auth",
    operation_id = "startPhoneChange",
    request_body = StartPhoneChangeBody,
    responses(
        (status = 200, description = "Code accepted for sending by WhatsApp; the current phone stays valid until the code is confirmed", body = PendingContactChangeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Invalid or current phone (field phone) or wrong password (field current_password)", body = ErrorBody),
        (status = 429, description = "rate_limited, daily_limit_reached or sending_unavailable, with Retry-After", body = ErrorBody),
        (status = 502, description = "The provider refused the send; the code can be asked again at once", body = ErrorBody),
    )
)]
async fn start_phone_change(
    State(use_cases): State<Arc<UseCases>>,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<StartPhoneChangeBody>, JsonRejection>,
) -> Result<Json<PendingContactChangeResponse>, UseCaseError> {
    let Json(body) = body?;
    let response = use_cases
        .start
        .handle(
            &user,
            StartContactChangeRequest {
                channel: ContactChannel::Phone,
                address: body.phone,
                current_password: body.current_password,
                ip: client_ip.limit_subject(),
            },
        )
        .await?;
    Ok(response.data.into())
}

#[utoipa::path(
    post,
    path = "/contact-changes/{channel}/codes",
    tag = "auth",
    operation_id = "resendContactChangeCode",
    params(("channel" = String, Path, description = "email or phone")),
    responses(
        (status = 200, description = "New code accepted for sending; the previous one no longer works", body = PendingContactChangeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Unknown channel, or no change started in this session in the last 30 minutes: start again", body = ErrorBody),
        (status = 429, description = "rate_limited, daily_limit_reached or sending_unavailable, with Retry-After", body = ErrorBody),
        (status = 502, description = "The provider refused the send; it can be asked again at once", body = ErrorBody),
    )
)]
async fn resend_contact_change_code(
    State(use_cases): State<Arc<UseCases>>,
    user: SignedInUser,
    client_ip: ClientIp,
    Path(channel): Path<String>,
) -> Result<Json<PendingContactChangeResponse>, UseCaseError> {
    let response = use_cases
        .resend
        .handle(
            &user,
            ResendContactCodeRequest {
                channel: ContactChannel::parse(&channel)?,
                ip: client_ip.limit_subject(),
            },
        )
        .await?;
    Ok(response.data.into())
}

#[utoipa::path(
    post,
    path = "/contact-changes/{channel}/confirm",
    tag = "auth",
    operation_id = "confirmContactChange",
    params(("channel" = String, Path, description = "email or phone")),
    request_body = ConfirmContactChangeBody,
    responses(
        (status = 200, description = "Changed; a notice goes to the previous e-mail (e-mail change) or to the current one (phone change)", body = ContactsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Unknown channel, or no change started in this session in the last 30 minutes: start again", body = ErrorBody),
        (status = 422, description = "On code: code_invalid, code_expired or code_blocked. On phone: the number belongs to another login, start again with another one", body = ErrorBody),
    )
)]
async fn confirm_contact_change(
    State(use_cases): State<Arc<UseCases>>,
    user: SignedInUser,
    actor: Option<Extension<Actor>>,
    Path(channel): Path<String>,
    body: Result<Json<ConfirmContactChangeBody>, JsonRejection>,
) -> Result<Json<ContactsResponse>, UseCaseError> {
    let channel = ContactChannel::parse(&channel)?;
    let Json(body) = body?;
    let contacts = tokio::spawn(async move {
        let response = use_cases
            .confirm
            .handle(
                &user,
                actor.as_deref(),
                ConfirmContactChangeRequest {
                    channel,
                    code: body.code,
                },
            )
            .await?;
        notify(use_cases, response.changed);
        Ok::<_, UseCaseError>(response.data)
    })
    .await
    .map_err(|_| UseCaseError::Internal("contact change confirmation stopped".into()))??;
    Ok(Json(ContactsResponse {
        data: ContactsDto {
            email: contacts.email.address().to_string(),
            phone: contacts.phone.as_e164().to_string(),
        },
    }))
}
