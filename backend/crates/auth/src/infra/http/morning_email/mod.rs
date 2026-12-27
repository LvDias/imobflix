use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, SignedInUser, UseCaseError};
use utoipa::{OpenApi, ToSchema};

use crate::application::usecases::morning_email::get::GetMorningEmailUseCase;
use crate::application::usecases::morning_email::update::{
    UpdateMorningEmailRequest, UpdateMorningEmailUseCase,
};
use crate::context::AuthContext;
use crate::infra::database::PostgresMorningEmailRepository;

#[derive(OpenApi)]
#[openapi(paths(get_morning_email, update_morning_email))]
pub struct ApiDoc;

#[derive(Clone)]
struct MorningEmailState {
    get: Arc<GetMorningEmailUseCase>,
    update: Arc<UpdateMorningEmailUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let repository = Arc::new(PostgresMorningEmailRepository::new(context.pool.clone()));
    let state = MorningEmailState {
        get: Arc::new(GetMorningEmailUseCase {
            morning_email_repository: repository.clone(),
        }),
        update: Arc::new(UpdateMorningEmailUseCase {
            morning_email_repository: repository,
            is_available: context.config.morning_email_enabled,
        }),
    };
    Router::new()
        .route(
            "/me/morning-email",
            get(get_morning_email).put(update_morning_email),
        )
        .with_state(state)
}

#[derive(Deserialize, ToSchema)]
struct MorningEmailBody {
    enabled: bool,
}

#[derive(Serialize, ToSchema)]
struct MorningEmailDto {
    enabled: bool,
}

#[derive(Serialize, ToSchema)]
struct MorningEmailResponse {
    data: MorningEmailDto,
}

#[utoipa::path(
    get,
    path = "/me/morning-email",
    tag = "auth",
    operation_id = "getMorningEmail",
    responses(
        (status = 200, description = "Whether the caller turned on the e-mail of the morning, off until then. Of the person, whatever the active account", body = MorningEmailResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
    )
)]
async fn get_morning_email(
    State(state): State<MorningEmailState>,
    user: SignedInUser,
) -> Result<Json<MorningEmailResponse>, UseCaseError> {
    let enabled = state.get.handle(&user).await?.data;
    Ok(Json(MorningEmailResponse {
        data: MorningEmailDto { enabled },
    }))
}

#[utoipa::path(
    put,
    path = "/me/morning-email",
    tag = "auth",
    operation_id = "updateMorningEmail",
    request_body = MorningEmailBody,
    responses(
        (status = 200, description = "Turned on, with the first e-mail on the next day, or off. Repeating it changes nothing", body = MorningEmailResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Invalid field, or turning it on while the e-mail of the morning is off for everybody (field enabled); turning it off always works", body = ErrorBody),
    )
)]
async fn update_morning_email(
    State(state): State<MorningEmailState>,
    user: SignedInUser,
    body: Result<Json<MorningEmailBody>, JsonRejection>,
) -> Result<Json<MorningEmailResponse>, UseCaseError> {
    let Json(MorningEmailBody { enabled }) = body?;
    let request = UpdateMorningEmailRequest { enabled };
    let enabled = state.update.handle(&user, request).await?.data;
    Ok(Json(MorningEmailResponse {
        data: MorningEmailDto { enabled },
    }))
}
