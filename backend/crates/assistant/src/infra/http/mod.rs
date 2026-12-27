mod answer;
mod ask;
mod conversation;
mod improve_text;

use std::sync::Arc;

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError, clock};
use time::OffsetDateTime;
use utoipa::{OpenApi, ToSchema};

use crate::application::usecases::settings::accept::{AcceptTextRequest, AcceptTextUseCase};
use crate::application::usecases::settings::choose::{
    ChooseSettingsRequest, ChooseSettingsUseCase,
};
use crate::application::usecases::settings::choose_personal_books::{
    ChoosePersonalBooksRequest, ChoosePersonalBooksUseCase,
};
use crate::application::usecases::settings::get::{GetSettingsRequest, GetSettingsUseCase};
use crate::context::{AssistantConfig, AssistantContext};
use crate::enterprise::entities::{AssistantStatus, TEXT_VERSION};
use crate::infra::database::{PostgresSettingsRepository, PostgresSpendRepository};

pub use answer::answer_lines;
pub use ask::ask_router;

#[derive(OpenApi)]
#[openapi(paths(
    get_assistant,
    choose_assistant,
    accept_assistant_text,
    choose_assistant_personal_books,
    ask::ask_assistant,
    improve_text::improve_text,
    conversation::list_assistant_conversations,
    conversation::get_assistant_conversation,
    conversation::erase_assistant_conversation
))]
pub struct ApiDoc;

#[derive(Clone)]
struct SettingsState {
    config: Option<AssistantConfig>,
    get: Arc<GetSettingsUseCase>,
    choose: Arc<ChooseSettingsUseCase>,
    accept: Arc<AcceptTextUseCase>,
    choose_personal_books: Arc<ChoosePersonalBooksUseCase>,
}

pub fn router(context: AssistantContext) -> Router {
    let conversations = conversation::router(&context);
    let conversation_repository = context.conversation_repository();
    let AssistantContext {
        pool,
        config,
        members,
        records,
    } = context;
    let settings = Arc::new(PostgresSettingsRepository::new(pool.clone()));
    let state = SettingsState {
        config: config.clone(),
        get: Arc::new(GetSettingsUseCase::new(
            config.clone(),
            members.clone(),
            settings.clone(),
            records,
            conversation_repository,
            Arc::new(PostgresSpendRepository::new(pool)),
        )),
        choose: Arc::new(ChooseSettingsUseCase::new(
            config.clone(),
            members.clone(),
            settings.clone(),
        )),
        choose_personal_books: Arc::new(ChoosePersonalBooksUseCase::new(
            config.clone(),
            members.clone(),
            settings.clone(),
        )),
        accept: Arc::new(AcceptTextUseCase::new(config, members, settings)),
    };
    Router::new()
        .route("/assistant", get(get_assistant).put(choose_assistant))
        .route("/assistant/acceptances", post(accept_assistant_text))
        .route(
            "/assistant/personal-books",
            put(choose_assistant_personal_books),
        )
        .with_state(state)
        .merge(conversations)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum AssistantStatusDto {
    Off,
    NewText,
    On,
}

impl From<AssistantStatus> for AssistantStatusDto {
    fn from(status: AssistantStatus) -> Self {
        match status {
            AssistantStatus::Off => Self::Off,
            AssistantStatus::NewText => Self::NewText,
            AssistantStatus::On => Self::On,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AssistantPersonalBooksDto {
    exists: bool,
    enabled: bool,
}

#[derive(Serialize, ToSchema)]
struct AssistantDto {
    status: AssistantStatusDto,
    text_version: i16,
    accepted: bool,
    can_manage: bool,
    has_conversations: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true)]
    enabled_at: Option<OffsetDateTime>,
    #[schema(required = true)]
    enabled_by_name: Option<String>,
    #[schema(required = true)]
    personal_books: Option<AssistantPersonalBooksDto>,
    #[schema(required = true)]
    used_percent: Option<i32>,
}

#[derive(Serialize, ToSchema)]
struct AssistantResponse {
    data: AssistantDto,
}

#[derive(Deserialize, ToSchema)]
struct ChooseAssistantBody {
    enabled: bool,
    text_version: i16,
}

#[derive(Deserialize, ToSchema)]
struct ChooseAssistantPersonalBooksBody {
    enabled: bool,
}

#[derive(Deserialize, ToSchema)]
struct AcceptAssistantTextBody {
    text_version: i16,
}

#[utoipa::path(
    get,
    path = "/assistant",
    tag = "assistant",
    operation_id = "getAssistant",
    responses(
        (status = 200, description = "The chat in this account. status is new_text while the owner has not accepted the current text: nobody sends messages. accepted is about the person asking and the current text_version. can_manage only for the owner, and so are enabled_at and enabled_by_name, while it is on, personal_books, and used_percent, how much of the ceiling of this month this account used, from 0 to 100: null for everybody else. enabled_by_name is null when that person left the account", body = AssistantResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "The server has no chat for this account", body = ErrorBody),
    )
)]
async fn get_assistant(
    State(state): State<SettingsState>,
    actor: Actor,
) -> Result<Json<AssistantResponse>, UseCaseError> {
    answer(&state, &actor).await
}

async fn answer(
    state: &SettingsState,
    actor: &Actor,
) -> Result<Json<AssistantResponse>, UseCaseError> {
    let request = GetSettingsRequest { now: clock::now() };
    let settings = state.get.handle(actor, request).await?.data;
    let (enabled_at, enabled_by_name) = match settings.enabled {
        Some(enabled) => (Some(enabled.at), enabled.by_name),
        None => (None, None),
    };
    Ok(Json(AssistantResponse {
        data: AssistantDto {
            status: settings.status.into(),
            text_version: TEXT_VERSION,
            accepted: settings.accepted,
            can_manage: settings.can_manage,
            has_conversations: settings.has_conversations,
            enabled_at,
            enabled_by_name,
            personal_books: settings
                .personal_books
                .map(|books| AssistantPersonalBooksDto {
                    exists: books.exists,
                    enabled: books.enabled,
                }),
            used_percent: settings.used_percent,
        },
    }))
}

#[utoipa::path(
    put,
    path = "/assistant",
    tag = "assistant",
    operation_id = "chooseAssistant",
    request_body = ChooseAssistantBody,
    responses(
        (status = 200, description = "The owner turned the chat on or off, or accepted a new text by turning it on again", body = AssistantResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner", body = ErrorBody),
        (status = 404, description = "The server has no chat for this account", body = ErrorBody),
        (status = 409, description = "text_version is not the current text: reload", body = ErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
    )
)]
async fn choose_assistant(
    State(state): State<SettingsState>,
    actor: Actor,
    body: Result<Json<ChooseAssistantBody>, JsonRejection>,
) -> Result<Json<AssistantResponse>, UseCaseError> {
    AssistantConfig::require(state.config.as_ref(), actor.workspace_id())?;
    let Json(body) = body?;
    let request = ChooseSettingsRequest {
        enabled: body.enabled,
        text_version: body.text_version,
        now: clock::now(),
    };
    state.choose.handle(&actor, request).await?;
    answer(&state, &actor).await
}

#[utoipa::path(
    post,
    path = "/assistant/acceptances",
    tag = "assistant",
    operation_id = "acceptAssistantText",
    request_body = AcceptAssistantTextBody,
    responses(
        (status = 204, description = "The person accepted the current text. Repeating changes nothing"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "The server has no chat for this account", body = ErrorBody),
        (status = 409, description = "The chat is not on, or text_version is not the current text", body = ErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
    )
)]
async fn accept_assistant_text(
    State(state): State<SettingsState>,
    actor: Actor,
    body: Result<Json<AcceptAssistantTextBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    AssistantConfig::require(state.config.as_ref(), actor.workspace_id())?;
    let Json(body) = body?;
    let request = AcceptTextRequest {
        text_version: body.text_version,
        now: clock::now(),
    };
    state.accept.handle(&actor, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/assistant/personal-books",
    tag = "assistant",
    operation_id = "chooseAssistantPersonalBooks",
    request_body = ChooseAssistantPersonalBooksBody,
    responses(
        (status = 200, description = "The owner let the chat read their personal books, or stopped it, only in their own conversations", body = AssistantResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not the owner", body = ErrorBody),
        (status = 404, description = "The server has no chat for this account", body = ErrorBody),
        (status = 409, description = "Turning it on while the chat is not on", body = ErrorBody),
        (status = 422, description = "Invalid body", body = ErrorBody),
    )
)]
async fn choose_assistant_personal_books(
    State(state): State<SettingsState>,
    actor: Actor,
    body: Result<Json<ChooseAssistantPersonalBooksBody>, JsonRejection>,
) -> Result<Json<AssistantResponse>, UseCaseError> {
    AssistantConfig::require(state.config.as_ref(), actor.workspace_id())?;
    let Json(body) = body?;
    let request = ChoosePersonalBooksRequest {
        enabled: body.enabled,
        now: clock::now(),
    };
    state.choose_personal_books.handle(&actor, request).await?;
    answer(&state, &actor).await
}
