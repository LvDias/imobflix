use std::sync::Arc;

use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::members::AssistantMembers;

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
