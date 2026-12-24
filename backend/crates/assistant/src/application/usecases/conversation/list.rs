use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::writer;
use crate::application::members::AssistantMembers;
use crate::application::records::AssistantRecords;
use crate::application::repositories::traits::ConversationRepository;
use crate::context::AssistantConfig;
use crate::enterprise::entities::{Conversation, ConversationStatus, LinkedRecord};

pub struct ListConversationsRequest {
    pub page: PageRequest,
}

pub struct ListConversationsResponse {
    pub data: Vec<(Conversation, ConversationStatus)>,
    pub meta: PageMeta,
}

pub struct ListConversationsUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    records: Arc<dyn AssistantRecords>,
    conversation_repository: Arc<dyn ConversationRepository>,
}

impl ListConversationsUseCase {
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
        request: ListConversationsRequest,
    ) -> Result<ListConversationsResponse, UseCaseError> {
        let writer = writer(self.config.as_ref(), self.members.as_ref(), actor).await?;
        let page = request.page;
        let (conversations, total) = self.conversation_repository.list(writer, page).await?;
        let mut linked: Vec<LinkedRecord> = conversations
            .iter()
            .flat_map(|conversation| conversation.records.iter().copied())
            .collect();
        linked.sort_unstable();
        linked.dedup();
        let answers = self.records.status(actor, &linked).await?;
        let data = conversations
            .into_iter()
            .map(|conversation| {
                let status = ConversationStatus::of(&conversation.records, &answers);
                (conversation, status)
            })
            .collect();
        Ok(ListConversationsResponse {
            data,
            meta: page.meta(total),
        })
    }
}
