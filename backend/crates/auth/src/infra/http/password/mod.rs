use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::routing::{post, put};
use axum::{Json, Router};
use serde::Deserialize;
use shared_kernel::{ErrorBody, SignedInUser, UseCaseError};
use utoipa::{OpenApi, ToSchema};

use crate::application::usecases::password::ChangedPassword;
use crate::application::usecases::password::change::{
    ChangePasswordRequest, ChangePasswordUseCase,
};
use crate::application::usecases::password::request_recovery::{
    RequestPasswordRecoveryRequest, RequestPasswordRecoveryUseCase,
};
use crate::application::usecases::password::reset::{ResetPasswordRequest, ResetPasswordUseCase};
use crate::application::usecases::password::send_change_notice::{
    SendChangeNoticeRequest, SendChangeNoticeUseCase,
};
use crate::application::usecases::password::send_recovery_link::{
    SendRecoveryLinkRequest, SendRecoveryLinkUseCase,
};
use crate::context::AuthContext;
use crate::infra::database::{
    PostgresMembershipRepository, PostgresPasswordRepository, PostgresUserRepository,
};
use crate::infra::http::client_ip::ClientIp;

#[cfg(test)]
mod tests;

#[derive(OpenApi)]
#[openapi(paths(change_password, request_password_recovery, reset_password))]
pub struct ApiDoc;

#[derive(Clone)]
struct PasswordState {
    change: Arc<ChangePasswordUseCase>,
    request_recovery: Arc<RequestPasswordRecoveryUseCase>,
    send_recovery_link: Arc<SendRecoveryLinkUseCase>,
    reset: Arc<ResetPasswordUseCase>,
    send_change_notice: Arc<SendChangeNoticeUseCase>,
}

impl PasswordState {
    fn notify(self, changed: ChangedPassword) {
        tokio::spawn(async move {
            let sent = self
                .send_change_notice
                .handle(SendChangeNoticeRequest { changed })
                .await;
            if let Err(error) = sent {
                tracing::error!(%error, "password change notice was not sent");
            }
        });
    }
}

async fn finish_even_if_disconnected(
    work: impl Future<Output = Result<(), UseCaseError>> + Send + 'static,
) -> Result<(), UseCaseError> {
    tokio::spawn(work)
        .await
        .map_err(|_| UseCaseError::Internal("password task stopped".into()))?
}

pub fn router(context: &AuthContext) -> Router {
    let users = Arc::new(PostgresUserRepository::new(context.pool.clone()));
    let memberships = Arc::new(PostgresMembershipRepository::new(context.pool.clone()));
    let passwords = Arc::new(PostgresPasswordRepository::new(context.pool.clone()));
    let state = PasswordState {
        change: Arc::new(ChangePasswordUseCase {
            user_repository: users.clone(),
            membership_repository: memberships.clone(),
            password_repository: passwords.clone(),
            password_hasher: context.password_hasher.clone(),
            current_password: context.current_password_check(),
        }),
        request_recovery: Arc::new(RequestPasswordRecoveryUseCase {
            rate_limiter: context.rate_limiter.clone(),
            emails_per_address: context.config.limits.recovery_emails_per_email,
            requests_per_ip: context.config.limits.recovery_requests_per_ip,
        }),
        send_recovery_link: Arc::new(SendRecoveryLinkUseCase {
            user_repository: users.clone(),
            password_repository: passwords.clone(),
            email_gateway: context.email_gateway.clone(),
            secrets: context.secrets.clone(),
            web_url: context.config.web_url.clone(),
        }),
        send_change_notice: Arc::new(SendChangeNoticeUseCase {
            email_gateway: context.email_gateway.clone(),
            web_url: context.config.web_url.clone(),
        }),
        reset: Arc::new(ResetPasswordUseCase {
            user_repository: users,
            membership_repository: memberships,
            password_repository: passwords,
            password_hasher: context.password_hasher.clone(),
            secrets: context.secrets.clone(),
        }),
    };
    Router::new()
        .route("/password", put(change_password))
        .route("/password-recoveries", post(request_password_recovery))
        .route("/password-resets", post(reset_password))
        .with_state(state)
}

#[derive(Deserialize, ToSchema)]
struct ChangePasswordBody {
    #[serde(default)]
    current_password: String,
    #[serde(default)]
    password: String,
}

#[derive(Deserialize, ToSchema)]
struct RequestPasswordRecoveryBody {
    #[serde(default)]
    email: String,
}

#[derive(Deserialize, ToSchema)]
struct ResetPasswordBody {
    #[serde(default)]
    token: String,
    #[serde(default)]
    password: String,
}

#[utoipa::path(
    put,
    path = "/password",
    tag = "password",
    operation_id = "changePassword",
    request_body = ChangePasswordBody,
    responses(
        (status = 204, description = "Password changed; every other session ended, the current one goes on"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Wrong current password (field current_password) or refused new one (field password)", body = ErrorBody),
        (status = 429, description = "Too many failed attempts, counted with the failed sign-ins", body = ErrorBody),
    )
)]
async fn change_password(
    State(state): State<PasswordState>,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<ChangePasswordBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Json(body) = body?;
    finish_even_if_disconnected(async move {
        let response = state
            .change
            .handle(
                &user,
                ChangePasswordRequest {
                    current_password: body.current_password,
                    password: body.password,
                    ip_subject: client_ip.limit_subject(),
                },
            )
            .await?;
        state.notify(response.data);
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/password-recoveries",
    tag = "password",
    operation_id = "requestPasswordRecovery",
    request_body = RequestPasswordRecoveryBody,
    responses(
        (status = 204, description = "Request accepted; same answer whether or not the e-mail has a login"),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Invalid e-mail", body = ErrorBody),
        (status = 429, description = "Too many requests for this e-mail or from this address", body = ErrorBody),
    )
)]
async fn request_password_recovery(
    State(state): State<PasswordState>,
    client_ip: ClientIp,
    body: Result<Json<RequestPasswordRecoveryBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Json(body) = body?;
    finish_even_if_disconnected(async move {
        let email = state
            .request_recovery
            .handle(RequestPasswordRecoveryRequest {
                email: body.email,
                ip_subject: client_ip.limit_subject(),
            })
            .await?
            .data;
        tokio::spawn(async move {
            let sent = state
                .send_recovery_link
                .handle(SendRecoveryLinkRequest { email })
                .await;
            if let Err(error) = sent {
                tracing::error!(%error, "password recovery link was not sent");
            }
        });
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/password-resets",
    tag = "password",
    operation_id = "resetPassword",
    request_body = ResetPasswordBody,
    responses(
        (status = 204, description = "Password changed and every session ended; does not sign in"),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Link expired, used or invalid", body = ErrorBody),
        (status = 422, description = "Refused password (field password); the link still works", body = ErrorBody),
    )
)]
async fn reset_password(
    State(state): State<PasswordState>,
    body: Result<Json<ResetPasswordBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Json(body) = body?;
    finish_even_if_disconnected(async move {
        let response = state
            .reset
            .handle(ResetPasswordRequest {
                token: body.token,
                password: body.password,
            })
            .await?;
        state.notify(response.data);
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
