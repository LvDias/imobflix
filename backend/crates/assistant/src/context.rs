use std::sync::Arc;

use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::members::AssistantMembers;
use crate::application::ports::{ChatTools, Model};
use crate::application::records::AssistantRecords;
use crate::application::repositories::traits::{ConversationRepository, SettingsRepository};
use crate::application::usecases::ask::AskUseCase;
use crate::application::usecases::improve_text::ImproveTextUseCase;
use crate::enterprise::entities::Ceilings;
use crate::infra::database::{
    PostgresConversationRepository, PostgresSettingsRepository, PostgresSpendRepository,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Workspaces {
    All,
    Only(Vec<Uuid>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistantConfig {
    pub workspaces: Workspaces,
    pub ceilings: Ceilings,
}

#[derive(Clone)]
pub struct AssistantContext {
    pub pool: PgPool,
    pub config: Option<AssistantConfig>,
    pub members: Arc<dyn AssistantMembers>,
    pub records: Arc<dyn AssistantRecords>,
}

impl AssistantContext {
    pub fn ask(&self, tools: Arc<dyn ChatTools>, model: Arc<dyn Model>) -> AskUseCase {
        AskUseCase {
            config: self.config.clone(),
            members: self.members.clone(),
            records: self.records.clone(),
            settings_repository: Arc::new(PostgresSettingsRepository::new(self.pool.clone())),
            conversation_repository: self.conversation_repository(),
            spend_repository: Arc::new(PostgresSpendRepository::new(self.pool.clone())),
            tools,
            model,
        }
    }

    pub(crate) fn improve_text(
        &self,
        tools: Arc<dyn ChatTools>,
        model: Arc<dyn Model>,
    ) -> ImproveTextUseCase {
        ImproveTextUseCase {
            config: self.config.clone(),
            spend_repository: Arc::new(PostgresSpendRepository::new(self.pool.clone())),
            tools,
            model,
        }
    }

    pub fn conversation_repository(&self) -> Arc<dyn ConversationRepository> {
        let (pool, records) = (self.pool.clone(), self.records.clone());
        Arc::new(PostgresConversationRepository::new(pool, records))
    }
}

impl AssistantConfig {
    pub(crate) fn require(
        config: Option<&Self>,
        workspace_id: Uuid,
    ) -> Result<&Self, UseCaseError> {
        let is_open = |config: &&Self| match &config.workspaces {
            Workspaces::All => true,
            Workspaces::Only(listed) => listed.contains(&workspace_id),
        };
        config
            .filter(is_open)
            .ok_or(UseCaseError::NotFound("assistant"))
    }
}

/// Answers finance, which decides what the chat reads of each book.
pub async fn are_personal_books_on(
    pool: &PgPool,
    members: &dyn AssistantMembers,
    workspace_id: Uuid,
    user_id: Uuid,
) -> Result<bool, UseCaseError> {
    let members = members.list(workspace_id).await?;
    let mut members = members.iter();
    let owner = members.find(|member| member.is_owner && member.user_id == user_id);
    match owner {
        Some(owner) => {
            PostgresSettingsRepository::new(pool.clone())
                .are_personal_books_on(workspace_id, owner.id)
                .await
        }
        None => Ok(false),
    }
}
