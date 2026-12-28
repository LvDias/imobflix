use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ErrorBody, SignedInUser, UseCaseError};
use utoipa::{OpenApi, ToSchema};

use crate::application::gateways::PushSubscription;
use crate::application::usecases::push_device::choose::ChoosePushDeviceUseCase;
use crate::context::AuthContext;

#[derive(OpenApi)]
#[openapi(paths(get_push_device, turn_on_push_device, turn_off_push_device))]
pub struct ApiDoc;

/// None: off, and each route answers as an unknown address.
type Choose = Option<Arc<ChoosePushDeviceUseCase>>;

pub fn router(context: &AuthContext) -> Router {
    let choose: Choose = context.choose_push_device().map(Arc::new);
    Router::new()
        .route(
            "/me/push-device",
            get(get_push_device)
                .put(turn_on_push_device)
                .delete(turn_off_push_device),
        )
        .with_state(choose)
}

fn unless_off(choose: Choose) -> Result<Arc<ChoosePushDeviceUseCase>, UseCaseError> {
    choose.ok_or(UseCaseError::NotFound("route"))
}

#[derive(Serialize, ToSchema)]
struct PushDeviceDto {
    public_key: String,
    is_on: bool,
}

#[derive(Serialize, ToSchema)]
struct PushDeviceResponse {
    data: PushDeviceDto,
}

#[derive(Deserialize, ToSchema)]
struct TurnOnPushDeviceBody {
    #[serde(default)]
    endpoint: String,
    #[serde(default)]
    p256dh: String,
    #[serde(default)]
    auth: String,
}

#[utoipa::path(
    get,
    path = "/me/push-device",
    tag = "session",
    operation_id = "getPushDevice",
    responses(
        (status = 200, description = "Whether this session gets the reminders with the site closed, and the key that the browser asks for", body = PushDeviceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "Turned off in this server", body = ErrorBody),
    )
)]
async fn get_push_device(
    State(choose): State<Choose>,
    user: SignedInUser,
) -> Result<Json<PushDeviceResponse>, UseCaseError> {
    let choose = unless_off(choose)?;
    Ok(Json(PushDeviceResponse {
        data: PushDeviceDto {
            public_key: choose.gateway.public_key().to_string(),
            is_on: choose.is_on(&user).await?,
        },
    }))
}

#[utoipa::path(
    put,
    path = "/me/push-device",
    tag = "session",
    operation_id = "turnOnPushDevice",
    request_body = TurnOnPushDeviceBody,
    responses(
        (status = 204, description = "This session gets the reminders with the site closed, at the address that its browser gave"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Turned off in this server", body = ErrorBody),
        (status = 422, description = "Not an address of a known push service, or not its keys (endpoint)", body = ErrorBody),
    )
)]
async fn turn_on_push_device(
    State(choose): State<Choose>,
    user: SignedInUser,
    body: Result<Json<TurnOnPushDeviceBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let choose = unless_off(choose)?;
    let Json(body) = body?;
    let subscription = PushSubscription {
        endpoint: body.endpoint,
        p256dh: body.p256dh,
        auth: body.auth,
    };
    choose.turn_on(&user, &subscription).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/me/push-device",
    tag = "session",
    operation_id = "turnOffPushDevice",
    responses(
        (status = 204, description = "This session gets no more reminders with the site closed. Repeating it changes nothing"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Turned off in this server", body = ErrorBody),
    )
)]
async fn turn_off_push_device(
    State(choose): State<Choose>,
    user: SignedInUser,
) -> Result<StatusCode, UseCaseError> {
    unless_off(choose)?.turn_off(&user).await?;
    Ok(StatusCode::NO_CONTENT)
}
