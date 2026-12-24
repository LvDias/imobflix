use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::writer;
use crate::application::members::AssistantMembers;
use crate::application::repositories::traits::ConversationRepository;
use crate::context::AssistantConfig;

pub struct EraseConversationRequest {
    pub id: Uuid,
}

pub struct EraseConversationUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    conversation_repository: Arc<dyn ConversationRepository>,
}

impl EraseConversationUseCase {
    pub fn new(
        config: Option<AssistantConfig>,
        members: Arc<dyn AssistantMembers>,
        conversation_repository: Arc<dyn ConversationRepository>,
    ) -> Self {
        Self {
            config,
            members,
            conversation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: EraseConversationRequest,
    ) -> Result<(), UseCaseError> {
        let writer = writer(self.config.as_ref(), self.members.as_ref(), actor).await?;
        if self
            .conversation_repository
            .erase(writer, request.id)
            .await?
        {
            Ok(())
        } else {
            Err(UseCaseError::NotFound("conversation"))
        }
    }
}
