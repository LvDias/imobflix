use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};

use crate::application::usecases::own_data::download::{
    DownloadOwnDataRequest, DownloadOwnDataUseCase,
};
use crate::application::usecases::own_data::get::GetDataCopyUseCase;
use crate::context::AuthContext;
use crate::infra::database::{
    PostgresOwnDataRepository, PostgresProfileRepository, PostgresTwoFactorRepository,
    PostgresUserRepository,
};
use crate::infra::http::client_ip::ClientIp;
use crate::infra::http::finish_even_if_disconnected;

mod sending;
#[cfg(test)]
mod tests;

const FILE_NAME: &str = "attachment; filename=\"meus-dados-imobflix.zip\"";

#[derive(OpenApi)]
#[openapi(paths(get_data_copy, download_own_data))]
pub struct ApiDoc;

#[derive(Clone)]
struct OwnDataState {
    get: Arc<GetDataCopyUseCase>,
    download: Arc<DownloadOwnDataUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let two_factors = Arc::new(PostgresTwoFactorRepository::new(context.pool.clone()));
    let own_data = Arc::new(PostgresOwnDataRepository::new(context.pool.clone()));
    let state = OwnDataState {
        get: Arc::new(GetDataCopyUseCase::new(own_data.clone())),
        download: Arc::new(DownloadOwnDataUseCase {
            user_repository: Arc::new(PostgresUserRepository::new(context.pool.clone())),
            two_factor_repository: two_factors,
            profile_repository: Arc::new(PostgresProfileRepository::new(
                context.pool.clone(),
                context.secrets.clone(),
            )),
            own_data_repository: own_data,
            own_dashboards: context.own_dashboards.clone(),
            own_records: context.own_records.clone(),
            storage: context.storage.clone(),
            current_password: context.current_password_check(),
            codes: context.two_factor_codes(),
            rate_limiter: context.rate_limiter.clone(),
            copies_per_user: context.config.limits.data_copies_per_user,
            slots: context.copy_slots.clone(),
            images_within: context.config.limits.data_copy_images_within.unsigned_abs(),
        }),
    };
    Router::new()
        .route("/me/data-copy", get(get_data_copy).post(download_own_data))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
struct DataCopyDto {
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required)]
    available_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
struct DataCopyResponseBody {
    data: DataCopyDto,
}

#[derive(Deserialize, ToSchema)]
struct DownloadOwnDataBody {
    #[serde(default)]
    current_password: String,
    /// An app or recovery code; only read with two steps on.
    #[serde(default)]
    code: String,
}

#[utoipa::path(
    get,
    path = "/me/data-copy",
    tag = "own_data",
    operation_id = "getDataCopy",
    responses(
        (status = 200, description = "available_at is the end of the 24 hours of wait after the password was recovered or the e-mail or phone changed, or null when the copy may be downloaded now", body = DataCopyResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
    )
)]
async fn get_data_copy(
    State(state): State<OwnDataState>,
    user: SignedInUser,
) -> Result<Json<DataCopyResponseBody>, UseCaseError> {
    let response = state.get.handle(&user).await?;
    Ok(Json(DataCopyResponseBody {
        data: DataCopyDto {
            available_at: response.available_at,
        },
    }))
}

#[utoipa::path(
    post,
    path = "/me/data-copy",
    tag = "own_data",
    operation_id = "downloadOwnData",
    request_body = DownloadOwnDataBody,
    responses(
        (status = 200, description = "A .zip with what the product keeps about the caller, made now and never stored: a page to read, the same data in JSON, the photo and the CRECI card", body = Vec<u8>, content_type = "application/zip"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Wrong password (field current_password) or, with two steps on, wrong password or code without saying which (field null)", body = ErrorBody),
        (status = 429, description = "Still in the 24 hours of wait (data_copy_on_hold), already 3 copies today (data_copy_limit), too many copies open now (data_copy_busy, does not count in the day), or too many wrong attempts", body = ErrorBody),
        (status = 502, description = "The photo or the card could not be read", body = ErrorBody),
    )
)]
async fn download_own_data(
    State(state): State<OwnDataState>,
    user: SignedInUser,
    client_ip: ClientIp,
    body: Result<Json<DownloadOwnDataBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let Json(body) = body?;
    let copy = finish_even_if_disconnected(async move {
        let request = DownloadOwnDataRequest {
            current_password: body.current_password,
            code: body.code,
            ip_subject: client_ip.limit_subject(),
        };
        state.download.handle(&user, request).await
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
        (header::CONTENT_LENGTH, copy.archive.len().into()),
    ];
    Ok((headers, sending::body(copy, sending::SEND_LIMIT)).into_response())
}
