use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use tokio::sync::watch;
use tracing::Instrument;
use utoipa::ToSchema;

use super::answer::asked_to_stop;
use crate::application::ports::{ChatTools, Model};
use crate::application::usecases::improve_text::{
    ImproveTextRequest, ImproveTextUseCase, ImprovedField,
};
use crate::context::{AssistantConfig, AssistantContext};

#[derive(Clone)]
pub(super) struct ImproveState {
    config: Option<AssistantConfig>,
    improve: Arc<ImproveTextUseCase>,
    stopping: watch::Receiver<bool>,
}

pub fn router(
    context: &AssistantContext,
    tools: Arc<dyn ChatTools>,
    model: Arc<dyn Model>,
    stopping: watch::Receiver<bool>,
) -> Router {
    let state = ImproveState {
        config: context.config.clone(),
        improve: Arc::new(context.improve_text(tools, model)),
        stopping,
    };
    Router::new()
        .route("/assistant/text-improvements", post(improve_text))
        .with_state(state)
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum ImprovedFieldDto {
    Presentation,
    Experience,
}

#[derive(Deserialize, ToSchema)]
pub(super) struct ImproveTextBody {
    field: ImprovedFieldDto,
    /// Up to 2,000 characters
    text: String,
}

#[derive(Serialize, ToSchema)]
pub(super) struct ImprovedTextDto {
    text: String,
}

#[derive(Serialize, ToSchema)]
pub(super) struct ImprovedTextResponse {
    data: ImprovedTextDto,
}

#[utoipa::path(
    post,
    path = "/assistant/text-improvements",
    tag = "assistant",
    operation_id = "improveText",
    request_body = ImproveTextBody,
    responses(
        (status = 200, description = "The same text, clearer and correct, up to 2,000 characters. Nothing is saved. It does not ask for the chat to be on", body = ImprovedTextResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "The server has no chat for this account", body = ErrorBody),
        (status = 409, description = "answer_refused: the model refused this text", body = ErrorBody),
        (status = 422, description = "Invalid body, or the text has a CPF or a CNPJ", body = ErrorBody),
        (status = 429, description = "daily_limit_reached or monthly_limit_reached, with Retry-After", body = ErrorBody),
        (status = 502, description = "No whole text came", body = ErrorBody),
    )
)]
pub(super) async fn improve_text(
    State(state): State<ImproveState>,
    actor: Actor,
    body: Result<Json<ImproveTextBody>, JsonRejection>,
) -> Result<Json<ImprovedTextResponse>, UseCaseError> {
    AssistantConfig::require(state.config.as_ref(), actor.workspace_id())?;
    actor.require_change()?;
    let Json(body) = body?;
    let request = ImproveTextRequest {
        field: match body.field {
            ImprovedFieldDto::Presentation => ImprovedField::Presentation,
            ImprovedFieldDto::Experience => ImprovedField::Experience,
        },
        text: body.text,
    };
    // In a task of its own, so that a page that closes does not leave the whole reserve charged.
    let improving = async move {
        let mut stopping = state.stopping;
        let stopping = asked_to_stop(&mut stopping);
        state.improve.handle(&actor, request, stopping).await
    };
    let improved = tokio::spawn(improving.in_current_span()).await;
    let improved =
        improved.map_err(|_| UseCaseError::Internal("the improvement died".into()))??;
    Ok(Json(ImprovedTextResponse {
        data: ImprovedTextDto {
            text: improved.text,
        },
    }))
}
