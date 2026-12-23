use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::members::{AssistantMembers, member_of};
use crate::application::repositories::traits::SettingsRepository;
use crate::context::AssistantConfig;
use crate::enterprise::entities::{AssistantStatus, TEXT_VERSION};

pub struct GetSettingsRequest;

#[derive(Debug, PartialEq)]
pub struct Settings {
    pub status: AssistantStatus,
    pub accepted: bool,
    pub can_manage: bool,
}

pub struct GetSettingsResponse {
    pub data: Settings,
}

pub struct GetSettingsUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    settings_repository: Arc<dyn SettingsRepository>,
}

impl GetSettingsUseCase {
    pub fn new(
        config: Option<AssistantConfig>,
        members: Arc<dyn AssistantMembers>,
        settings_repository: Arc<dyn SettingsRepository>,
    ) -> Self {
        Self {
            config,
            members,
            settings_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _: GetSettingsRequest,
    ) -> Result<GetSettingsResponse, UseCaseError> {
        let workspace_id = actor.workspace_id();
        AssistantConfig::require(self.config.as_ref(), workspace_id)?;
        let member = member_of(self.members.as_ref(), actor).await?;
        let latest = self.settings_repository.latest_choice(workspace_id).await?;
        let accepted = self
            .settings_repository
            .has_accepted(workspace_id, member.id, TEXT_VERSION)
            .await?;
        Ok(GetSettingsResponse {
            data: Settings {
                status: AssistantStatus::of(latest.as_ref()),
                accepted,
                can_manage: member.is_owner,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::*;
    use crate::context::Workspaces;

    #[tokio::test]
    async fn starts_off_and_only_the_owner_manages() {
        let scene = Scene::new();
        let owner = scene.get(&scene.owner).await.unwrap();
        assert_eq!(
            owner,
            Settings {
                status: AssistantStatus::Off,
                accepted: false,
                can_manage: true,
            }
        );
        assert!(!scene.get(&scene.broker).await.unwrap().can_manage);
    }

    #[tokio::test]
    async fn does_not_exist_without_the_key_or_out_of_the_list() {
        let other = Workspaces::Only(vec![uuid::Uuid::now_v7()]);
        for config in [None, Some(AssistantConfig { workspaces: other })] {
            let mut scene = Scene::new();
            scene.config = config;
            let asked = scene.get(&scene.owner).await;
            assert!(matches!(asked, Err(UseCaseError::NotFound(_))));
            let chosen = scene.choose(&scene.owner, true, TEXT_VERSION).await;
            assert!(matches!(chosen, Err(UseCaseError::NotFound(_))));
            let accepted = scene.accept(&scene.owner, TEXT_VERSION).await;
            assert!(matches!(accepted, Err(UseCaseError::NotFound(_))));
        }
    }
}
