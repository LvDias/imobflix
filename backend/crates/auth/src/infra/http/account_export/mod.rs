use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};

use crate::application::usecases::account_export::download::DownloadAccountExportUseCase;
use crate::application::usecases::account_export::get::GetAccountExportUseCase;
use crate::application::usecases::account_export::request::{
    Confirmation, RequestAccountExportUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::entities::{AccountExport, AccountExportStatus};
use crate::infra::database::{PostgresAccountExportRepository, PostgresOwnDataRepository};
use crate::infra::http::client_ip::ClientIp;
use crate::infra::http::finish_even_if_disconnected;

const FILE_NAME: &str = "attachment; filename=\"conta-imobflix.zip\"";

#[derive(OpenApi)]
#[openapi(paths(get_account_export, request_account_export, download_account_export))]
pub struct ApiDoc;

#[derive(Clone)]
struct AccountExportState {
    get: Arc<GetAccountExportUseCase>,
    request: Arc<RequestAccountExportUseCase>,
    download: Arc<DownloadAccountExportUseCase>,
}

/// Off, none of its routes exists.
pub fn router(context: &AuthContext) -> Router {
    let sheets = context.account_sheets.clone();
    let Some(sheets) = sheets.filter(|_| context.config.account_export_enabled) else {
        return Router::new();
    };
    let exports = Arc::new(PostgresAccountExportRepository::new(context.pool.clone()));
    let own_data = Arc::new(PostgresOwnDataRepository::new(context.pool.clone()));
    let state = AccountExportState {
        get: Arc::new(GetAccountExportUseCase {
            account_export_repository: exports.clone(),
            own_data_repository: own_data.clone(),
        }),
        request: Arc::new(RequestAccountExportUseCase {
            account_export_repository: exports.clone(),
            own_data_repository: own_data.clone(),
            identity_check: context.identity_check(),
            rate_limiter: context.rate_limiter.clone(),
            exports_per_account: context.config.limits.account_exports_per_account,
        }),
        download: Arc::new(DownloadAccountExportUseCase {
            account_export_repository: exports,
            own_data_repository: own_data,
            sheets,
            storage: context.storage.clone(),
            identity_check: context.identity_check(),
        }),
    };
    Router::new()
        .route(
            "/account-export",
            get(get_account_export).post(request_account_export),
        )
        .route("/account-export/download", post(download_account_export))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum AccountExportStatusDto {
    Preparing,
    Ready,
    Failed,
    TooLarge,
    Gone,
}

#[derive(Serialize, ToSchema)]
struct AccountExportFileDto {
    status: AccountExportStatusDto,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required)]
    expires_at: Option<OffsetDateTime>,
}

impl From<AccountExport> for AccountExportFileDto {
    fn from(export: AccountExport) -> Self {
        let is_open = export.is_open_to_download(clock::now());
        Self {
            status: match export.status {
                AccountExportStatus::Waiting | AccountExportStatus::Building => {
                    AccountExportStatusDto::Preparing
                }
                AccountExportStatus::Ready if is_open => AccountExportStatusDto::Ready,
                AccountExportStatus::Ready | AccountExportStatus::Removed => {
                    AccountExportStatusDto::Gone
                }
                AccountExportStatus::Failed => AccountExportStatusDto::Failed,
                AccountExportStatus::TooLarge => AccountExportStatusDto::TooLarge,
            },
            expires_at: export.expires_at.filter(|_| is_open),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AccountExportDto {
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required)]
    available_at: Option<OffsetDateTime>,
    #[schema(required)]
    file: Option<AccountExportFileDto>,
}

#[derive(Serialize, ToSchema)]
struct AccountExportResponse {
    data: AccountExportDto,
}

#[derive(Deserialize, ToSchema)]
struct AccountExportBody {
    #[serde(default)]
    current_password: String,
    /// An app or recovery code; only read with two steps on.
    #[serde(default)]
    code: String,
}

impl AccountExportBody {
    fn from_ip(self, client_ip: &ClientIp) -> Confirmation {
        Confirmation {
            current_password: self.current_password,
            code: self.code,
            ip_subject: client_ip.limit_subject(),
        }
    }
}

#[utoipa::path(
    get,
    path = "/account-export",
    tag = "account_export",
    operation_id = "getAccountExport",
    responses(
        (status = 200, description = "The last file that the caller asked for in the active account, null when there was none: preparing, ready until expires_at, failed, too_large or gone. available_at is the end of the 24 hours of wait after the password was recovered or the e-mail or phone changed, or null", body = AccountExportResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner of an individual account", body = ErrorBody),
        (status = 404, description = "The file of the account is turned off", body = ErrorBody),
    )
)]
async fn get_account_export(
    State(state): State<AccountExportState>,
    actor: Actor,
) -> Result<Json<AccountExportResponse>, UseCaseError> {
    let response = state.get.handle(&actor).await?;
    Ok(Json(AccountExportResponse {
        data: AccountExportDto {
            available_at: response.available_at,
            file: response.last.map(Into::into),
        },
    }))
}

#[utoipa::path(
    post,
    path = "/account-export",
    tag = "account_export",
    operation_id = "requestAccountExport",
    request_body = AccountExportBody,
    responses(
        (status = 202, description = "Asked: the file with the customers and the deals of the active account is prepared in the background, and the one of before ends. The person is told by e-mail", body = AccountExportResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin, or not the owner of an individual account", body = ErrorBody),
        (status = 404, description = "The file of the account is turned off", body = ErrorBody),
        (status = 409, description = "Already preparing one for this account (refused)", body = ErrorBody),
        (status = 422, description = "Wrong password (field current_password) or, with two steps on, wrong password or code without saying which (field null)", body = ErrorBody),
        (status = 429, description = "Still in the 24 hours of wait (data_copy_on_hold), already 2 today for this account (account_export_limit), or too many wrong attempts", body = ErrorBody),
    )
)]
async fn request_account_export(
    State(state): State<AccountExportState>,
    actor: Actor,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<AccountExportBody>, JsonRejection>,
) -> Result<(StatusCode, Json<AccountExportResponse>), UseCaseError> {
    let Json(body) = body?;
    let export = finish_even_if_disconnected(async move {
        let request = body.from_ip(&client_ip);
        state.request.handle(&actor, &user, request).await
    })
    .await?;
    let data = AccountExportDto {
        available_at: None,
        file: Some(export.into()),
    };
    Ok((StatusCode::ACCEPTED, Json(AccountExportResponse { data })))
}

#[utoipa::path(
    post,
    path = "/account-export/download",
    tag = "account_export",
    operation_id = "downloadAccountExport",
    request_body = AccountExportBody,
    responses(
        (status = 200, description = "The .zip that the caller asked for: a spreadsheet of customers, one of deals and a text that says what is left out. CPF, CNPJ and RG only with their 2 last characters", body = Vec<u8>, content_type = "application/zip"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin, or not the owner of an individual account", body = ErrorBody),
        (status = 404, description = "The file of the account is turned off", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: there is no file, it ended, or a customer was erased or asked to be since it was made", body = ErrorBody),
        (status = 422, description = "Wrong password (field current_password) or, with two steps on, wrong password or code without saying which (field null)", body = ErrorBody),
        (status = 429, description = "Still in the 24 hours of wait (data_copy_on_hold), or too many wrong attempts", body = ErrorBody),
        (status = 502, description = "The storage did not answer", body = ErrorBody),
    )
)]
async fn download_account_export(
    State(state): State<AccountExportState>,
    actor: Actor,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<AccountExportBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let Json(body) = body?;
    let file = finish_even_if_disconnected(async move {
        let request = body.from_ip(&client_ip);
        state.download.handle(&actor, &user, request).await
    })
    .await?;
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/zip"),
        ),
        (
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static(FILE_NAME),
        ),
        (header::CONTENT_LENGTH, file.size.into()),
    ];
    Ok((headers, file.body).into_response())
}
