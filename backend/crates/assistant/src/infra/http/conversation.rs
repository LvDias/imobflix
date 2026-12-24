use std::sync::Arc;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, PageRequest, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::conversation::erase::{
    EraseConversationRequest, EraseConversationUseCase,
};
use crate::application::usecases::conversation::get::{
    GetConversationRequest, GetConversationUseCase,
};
use crate::application::usecases::conversation::list::{
    ListConversationsRequest, ListConversationsUseCase,
};
use crate::context::{AssistantConfig, AssistantContext};
use crate::enterprise::entities::{Author, Conversation, ConversationStatus, Message};

#[derive(Clone)]
pub(super) struct ConversationState {
    config: Option<AssistantConfig>,
    list: Arc<ListConversationsUseCase>,
    get: Arc<GetConversationUseCase>,
    erase: Arc<EraseConversationUseCase>,
}

pub fn router(context: &AssistantContext) -> Router {
    let repository = context.conversation_repository();
    let AssistantContext {
        config,
        members,
        records,
        ..
    } = context;
    let state = ConversationState {
        config: config.clone(),
        list: Arc::new(ListConversationsUseCase::new(
            config.clone(),
            members.clone(),
            records.clone(),
            repository.clone(),
        )),
        get: Arc::new(GetConversationUseCase::new(
            config.clone(),
            members.clone(),
            records.clone(),
            repository.clone(),
        )),
        erase: Arc::new(EraseConversationUseCase::new(
            config.clone(),
            members.clone(),
            repository,
        )),
    };
    Router::new()
        .route(
            "/assistant/conversations",
            get(list_assistant_conversations),
        )
        .route(
            "/assistant/conversations/{id}",
            get(get_assistant_conversation).delete(erase_assistant_conversation),
        )
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ConversationStatusDto {
    Open,
    ReadOnly,
    Unavailable,
}

impl From<ConversationStatus> for ConversationStatusDto {
    fn from(status: ConversationStatus) -> Self {
        match status {
            ConversationStatus::Open => Self::Open,
            ConversationStatus::PersonalBooksOff | ConversationStatus::Anonymized => Self::ReadOnly,
            ConversationStatus::Unavailable => Self::Unavailable,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ReadOnlyReasonDto {
    Anonymized,
    PersonalBook,
}

#[derive(Serialize, ToSchema)]
struct ConversationDto {
    id: Uuid,
    status: ConversationStatusDto,
    #[schema(required = true)]
    read_only_reason: Option<ReadOnlyReasonDto>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true)]
    created_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true)]
    last_message_at: Option<OffsetDateTime>,
}

impl From<(Conversation, ConversationStatus)> for ConversationDto {
    fn from((conversation, status): (Conversation, ConversationStatus)) -> Self {
        let is_shown = status != ConversationStatus::Unavailable;
        Self {
            id: conversation.id,
            status: status.into(),
            read_only_reason: match status {
                ConversationStatus::Anonymized => Some(ReadOnlyReasonDto::Anonymized),
                ConversationStatus::PersonalBooksOff => Some(ReadOnlyReasonDto::PersonalBook),
                ConversationStatus::Open | ConversationStatus::Unavailable => None,
            },
            created_at: is_shown.then_some(conversation.created_at),
            last_message_at: is_shown.then_some(conversation.last_message_at),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum MessageAuthorDto {
    Person,
    Assistant,
}

#[derive(Serialize, ToSchema)]
pub(super) struct ConversationMessageDto {
    id: Uuid,
    author: MessageAuthorDto,
    text: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    /// Screens and records of the answer, built by the server
    links: Vec<ConversationLinkDto>,
    /// The answer has a contact or an address that did not come from a field of a record
    has_outside_contact: bool,
    /// The person stopped the answer
    is_interrupted: bool,
    /// The question of this answer. Two asked at the same time may come before either answer
    #[schema(required = true)]
    answer_to: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
struct ConversationLinkDto {
    label: String,
    href: String,
}

impl From<Message> for ConversationMessageDto {
    fn from(message: Message) -> Self {
        Self {
            id: message.id,
            author: match message.author {
                Author::Person => MessageAuthorDto::Person,
                Author::Assistant => MessageAuthorDto::Assistant,
            },
            text: message.body,
            created_at: message.created_at,
            links: message
                .links
                .into_iter()
                .map(|link| ConversationLinkDto {
                    label: link.label,
                    href: link.href,
                })
                .collect(),
            has_outside_contact: message.has_outside_contact,
            is_interrupted: message.is_interrupted,
            answer_to: message.answer_to,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(super) struct ConversationListResponse {
    data: Vec<ConversationDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
struct ConversationDetailDto {
    #[serde(flatten)]
    conversation: ConversationDto,
    messages: Vec<ConversationMessageDto>,
}

#[derive(Serialize, ToSchema)]
pub(super) struct ConversationResponse {
    data: ConversationDetailDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(super) struct ListConversationsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/assistant/conversations",
    tag = "assistant",
    operation_id = "listAssistantConversations",
    params(ListConversationsQuery),
    responses(
        (status = 200, description = "The conversations of the person asking in this account, the last used first, also while the chat is off. read_only cannot be continued; unavailable can only be erased, and comes without dates", body = ConversationListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "The server has no chat for this account", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
pub(super) async fn list_assistant_conversations(
    State(state): State<ConversationState>,
    actor: Actor,
    query: Result<Query<ListConversationsQuery>, QueryRejection>,
) -> Result<Json<ConversationListResponse>, UseCaseError> {
    AssistantConfig::require(state.config.as_ref(), actor.workspace_id())?;
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let request = ListConversationsRequest { page };
    let response = state.list.handle(&actor, request).await?;
    Ok(Json(ConversationListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/assistant/conversations/{id}",
    tag = "assistant",
    operation_id = "getAssistantConversation",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "A conversation of the person asking. An unavailable one comes without dates nor messages", body = ConversationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "Not found, of somebody else, or the server has no chat for this account", body = ErrorBody),
    )
)]
pub(super) async fn get_assistant_conversation(
    State(state): State<ConversationState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ConversationResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("conversation"))?;
    let found = state
        .get
        .handle(&actor, GetConversationRequest { id })
        .await?;
    Ok(Json(ConversationResponse {
        data: ConversationDetailDto {
            conversation: (found.conversation, found.status).into(),
            messages: found.messages.into_iter().map(Into::into).collect(),
        },
    }))
}

#[utoipa::path(
    delete,
    path = "/assistant/conversations/{id}",
    tag = "assistant",
    operation_id = "eraseAssistantConversation",
    params(("id" = Uuid, Path)),
    responses(
        (status = 204, description = "The texts and the links were erased for good"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No workspace yet", body = ErrorBody),
        (status = 404, description = "Not found, of somebody else, or the server has no chat for this account", body = ErrorBody),
    )
)]
pub(super) async fn erase_assistant_conversation(
    State(state): State<ConversationState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("conversation"))?;
    state
        .erase
        .handle(&actor, EraseConversationRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
