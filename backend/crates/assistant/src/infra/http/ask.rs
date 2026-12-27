use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
use shared_kernel::{Actor, ErrorBody, SignedInUser, UseCaseError};
use tokio::sync::watch;
use utoipa::ToSchema;
use uuid::Uuid;

use super::answer::{AnswerEventDto, answer_lines};
use super::improve_text;
use crate::application::ports::{ChatSessions, ChatTools, Model};
use crate::application::usecases::ask::{AskRequest, AskUseCase};
use crate::context::{AssistantConfig, AssistantContext};

#[derive(Clone)]
pub(super) struct AskState {
    config: Option<AssistantConfig>,
    ask: Arc<AskUseCase>,
    sessions: Arc<dyn ChatSessions>,
    stopping: watch::Receiver<bool>,
}

/// Apart from `router`, because `tools` call the rest of the API.
pub fn ask_router(
    context: &AssistantContext,
    sessions: Arc<dyn ChatSessions>,
    tools: Arc<dyn ChatTools>,
    model: Arc<dyn Model>,
    improver: Arc<dyn Model>,
    stopping: watch::Receiver<bool>,
) -> Router {
    let improving = improve_text::router(context, tools.clone(), improver, stopping.clone());
    let state = AskState {
        config: context.config.clone(),
        ask: Arc::new(context.ask(tools, model)),
        sessions,
        stopping,
    };
    Router::new()
        .route("/assistant/messages", post(ask_assistant))
        .with_state(state)
        .merge(improving)
}

#[derive(Deserialize, ToSchema)]
pub(super) struct AskAssistantBody {
    /// Without it a new conversation starts
    conversation_id: Option<Uuid>,
    /// Made by the page for each question and repeated until `started` or an error arrives, so that a lost answer is not
    /// asked twice
    action_id: Option<Uuid>,
    /// Up to 4,000 characters
    question: String,
}

#[utoipa::path(
    post,
    path = "/assistant/messages",
    tag = "assistant",
    operation_id = "askAssistant",
    request_body = AskAssistantBody,
    responses(
        (status = 200, description = "One JSON object in each line, until done or error. Closing the response stops the answer", body = AnswerEventDto, content_type = "application/x-ndjson"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "The conversation does not exist or is of somebody else, the action_id is of an erased question or of somebody else, or the server has no chat for this account", body = ErrorBody),
        (status = 409, description = "The chat is not on, the person did not accept the current text, the conversation cannot be continued, conversation_too_long, answer_in_progress when a question with this action_id has no answer stored yet, or the action_id is of another question of this person", body = ErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
        (status = 429, description = "daily_limit_reached or monthly_limit_reached, with Retry-After", body = ErrorBody),
    )
)]
pub(super) async fn ask_assistant(
    State(state): State<AskState>,
    actor: Actor,
    user: SignedInUser,
    body: Result<Json<AskAssistantBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    AssistantConfig::require(state.config.as_ref(), actor.workspace_id())?;
    actor.require_change()?;
    let Json(body) = body?;
    let session = state.sessions.open(user, actor.workspace_id());
    let request = AskRequest {
        action_id: body.action_id,
        conversation_id: body.conversation_id,
        question: body.question,
    };
    answer_lines(state.ask, session, request, state.stopping).await
}
