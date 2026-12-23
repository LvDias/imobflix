use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use serde_json::Value;
use shared_kernel::{Actor, Channel, UseCaseError};
use tower::ServiceExt;

use crate::Tool;

const ANSWER_LIMIT: usize = 2 * 1024 * 1024;

pub async fn call(
    api: &Router,
    actor: Actor,
    tool: &Tool,
    input: &Value,
) -> Result<Value, UseCaseError> {
    if actor.channel() != Channel::Assistant {
        return Err(UseCaseError::Forbidden);
    }
    let internal = |error: String| UseCaseError::Internal(error);
    let request = Request::builder()
        .method(tool.method)
        .uri(tool.request(input)?.uri())
        .extension(actor)
        .body(Body::empty())
        .map_err(|error| internal(error.to_string()))?;
    let response = match api.clone().oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    };
    let status = response.status();
    if !status.is_success() {
        return Err(match status {
            StatusCode::UNAUTHORIZED => UseCaseError::Unauthorized,
            StatusCode::FORBIDDEN => UseCaseError::Forbidden,
            StatusCode::NOT_FOUND => UseCaseError::NotFound("record"),
            StatusCode::UNPROCESSABLE_ENTITY => {
                UseCaseError::validation("input", "Valor inválido.")
            }
            status => internal(format!("{} answered {status}", tool.name)),
        });
    }
    let body = to_bytes(response.into_body(), ANSWER_LIMIT)
        .await
        .map_err(|error| internal(error.to_string()))?;
    let body = serde_json::from_slice(&body).map_err(|error| internal(error.to_string()))?;
    Ok(tool.answer(input, &body))
}
