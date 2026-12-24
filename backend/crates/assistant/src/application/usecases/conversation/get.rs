use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::writer;
use crate::application::members::AssistantMembers;
use crate::application::records::AssistantRecords;
use crate::application::repositories::traits::ConversationRepository;
use crate::context::AssistantConfig;
use crate::enterprise::entities::{Conversation, ConversationStatus, Message};

pub struct GetConversationRequest {
    pub id: Uuid,
}

pub struct GetConversationResponse {
    pub conversation: Conversation,
    pub status: ConversationStatus,
    pub messages: Vec<Message>,
}

pub struct GetConversationUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    records: Arc<dyn AssistantRecords>,
    conversation_repository: Arc<dyn ConversationRepository>,
}

impl GetConversationUseCase {
    pub fn new(
        config: Option<AssistantConfig>,
        members: Arc<dyn AssistantMembers>,
        records: Arc<dyn AssistantRecords>,
        conversation_repository: Arc<dyn ConversationRepository>,
    ) -> Self {
        Self {
            config,
            members,
            records,
            conversation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetConversationRequest,
    ) -> Result<GetConversationResponse, UseCaseError> {
        let writer = writer(self.config.as_ref(), self.members.as_ref(), actor).await?;
        let messages = self
            .conversation_repository
            .messages(writer, request.id)
            .await?;
        let conversation = self
            .conversation_repository
            .find(writer, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("conversation"))?;
        let answers = self.records.status(actor, &conversation.records).await?;
        let status = ConversationStatus::of(&conversation.records, &answers);
        let messages = if status == ConversationStatus::Unavailable {
            Vec::new()
        } else {
            messages
        };
        Ok(GetConversationResponse {
            conversation,
            status,
            messages,
        })
    }
}
