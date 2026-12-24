use std::sync::Arc;

use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::members::AssistantMembers;
use crate::application::records::AssistantRecords;
use crate::application::repositories::traits::ConversationRepository;
use crate::infra::database::PostgresConversationRepository;

#[derive(Debug, Clone, PartialEq)]
pub enum Workspaces {
    All,
    Only(Vec<Uuid>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistantConfig {
    pub workspaces: Workspaces,
}

#[derive(Clone)]
pub struct AssistantContext {
    pub pool: PgPool,
    pub config: Option<AssistantConfig>,
    pub members: Arc<dyn AssistantMembers>,
    pub records: Arc<dyn AssistantRecords>,
}

impl AssistantContext {
    pub fn conversation_repository(&self) -> Arc<dyn ConversationRepository> {
        let (pool, records) = (self.pool.clone(), self.records.clone());
        Arc::new(PostgresConversationRepository::new(pool, records))
    }
}

impl AssistantConfig {
    pub(crate) fn require(config: Option<&Self>, workspace_id: Uuid) -> Result<(), UseCaseError> {
        let is_open = config.is_some_and(|config| match &config.workspaces {
            Workspaces::All => true,
            Workspaces::Only(listed) => listed.contains(&workspace_id),
        });
        if is_open {
            Ok(())
        } else {
            Err(UseCaseError::NotFound("assistant"))
        }
    }
}
