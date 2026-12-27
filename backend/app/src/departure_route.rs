use std::sync::Arc;

use auth::{AuthContext, TermsOutdated};
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Extension, Json, Router, middleware};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ClientIp, Encryption, ErrorBody, SignedInUser, UseCaseError};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::departures::{StartDeparture, StartDepartureRequest};

/// Here and not in a module: the departure crosses two of them (ADR 0003).
pub fn router(pool: PgPool, auth: &AuthContext, encryption: Encryption) -> Router {
    Router::new()
        .route("/member-departures/start", post(start_departure))
        .layer(middleware::from_fn_with_state(
            auth.clone(),
            auth::resolve_client_ip,
        ))
        .with_state(Arc::new(StartDeparture {
            pool,
            encryption,
            auth: auth.clone(),
        }))
}

#[derive(Deserialize, ToSchema)]
pub struct StartDepartureBody {
    /// Who leaves. Null, or the own id, is who asks.
    member_id: Option<Uuid>,
    /// From the preview that was read.
    version: String,
    /// Of who confirms, never of who is removed.
    current_password: String,
    /// The code of the app or a recovery code, when who confirms has two-factor on. Otherwise it is ignored.
    code: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct StartDepartureResponse {
    data: StartedDepartureDto,
}

#[derive(Serialize, ToSchema)]
pub struct StartedDepartureDto {
    id: Uuid,
}

#[utoipa::path(
    post,
    path = "/api/member-departures/start",
    tag = "departure",
    operation_id = "startDeparture",
    request_body = StartDepartureBody,
    responses(
        (status = 201, description = "The membership ended and the customers who leave are hidden from the agency. It cannot be undone. The id opens /departures/{id} for who left and /member-departures/{id} for the agency", body = StartDepartureResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an agency, the owner leaving, or somebody this person may not remove. terms_outdated: a version of the terms has to be accepted before removing somebody, and any member_id counts as removing. Leaving, without it, does not wait for the acceptance", body = ErrorBody),
        (status = 404, description = "Not an active member of this agency: also when they already left", body = ErrorBody),
        (status = 409, description = "conflict: the preview changed, read it again. refused, with the message to show: departures are off, somebody else is changing these customers now, or nobody would be left to answer a request. Nothing changed and the code was not used", body = ErrorBody),
        (status = 422, description = "Field current_password or code. code also when it is missing and who confirms has two-factor on", body = ErrorBody),
        (status = 429, description = "Too many attempts, wrong passwords or wrong codes, or more removals in a day than an admin may make, with Retry-After", body = ErrorBody),
    )
)]
pub async fn start_departure(
    State(departures): State<Arc<StartDeparture>>,
    actor: Actor,
    signed_in: SignedInUser,
    client_ip: ClientIp,
    outdated: Option<Extension<TermsOutdated>>,
    body: Result<Json<StartDepartureBody>, JsonRejection>,
) -> Result<(StatusCode, Json<StartDepartureResponse>), UseCaseError> {
    let Json(body) = body?;
    if outdated.is_some() && body.member_id.is_some() {
        return Err(UseCaseError::TermsOutdated);
    }
    let request = StartDepartureRequest {
        member_id: body.member_id,
        version: body.version,
        current_password: body.current_password,
        code: body.code,
        ip_subject: client_ip.limit_subject(),
    };
    let id = departures.handle(&actor, &signed_in, request).await?;
    let data = StartedDepartureDto { id };
    Ok((StatusCode::CREATED, Json(StartDepartureResponse { data })))
}
