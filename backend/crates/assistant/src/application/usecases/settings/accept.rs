use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::require_current_text;
use crate::application::members::{AssistantMembers, member_of};
use crate::application::repositories::traits::SettingsRepository;
use crate::context::AssistantConfig;
use crate::enterprise::entities::{Acceptance, AssistantStatus};

pub struct AcceptTextRequest {
    pub text_version: i16,
    pub now: OffsetDateTime,
}

pub struct AcceptTextUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    settings_repository: Arc<dyn SettingsRepository>,
}

impl AcceptTextUseCase {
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
        request: AcceptTextRequest,
    ) -> Result<(), UseCaseError> {
        actor.require_change()?;
        let workspace_id = actor.workspace_id();
        AssistantConfig::require(self.config.as_ref(), workspace_id)?;
        let member = member_of(self.members.as_ref(), actor).await?;
        require_current_text(request.text_version)?;
        let latest = self.settings_repository.latest_choice(workspace_id).await?;
        if AssistantStatus::of(latest.as_ref()) != AssistantStatus::On {
            return Err(UseCaseError::Conflict("assistant is not on".into()));
        }
        let accepted = self
            .settings_repository
            .has_accepted(workspace_id, member.id, request.text_version)
            .await?;
        if accepted {
            return Ok(());
        }
        let acceptance = Acceptance {
            id: Uuid::now_v7(),
            workspace_id,
            member_id: member.id,
            text_version: request.text_version,
            accepted_at: request.now,
        };
        let event = AuditEntry::new(
            actor,
            AuditAction::Created,
            "assistant.acceptance",
            acceptance.id,
            AuditChanges::new().value("text_version", acceptance.text_version),
        )
        .into_event(workspace_id)?;
        self.settings_repository.accept(&acceptance, &event).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::*;
    use crate::enterprise::entities::TEXT_VERSION;

    #[tokio::test]
    async fn each_person_accepts_once_and_only_for_themselves() {
        let scene = Scene::new();
        let accepted = scene.accept(&scene.broker, TEXT_VERSION).await;
        assert!(matches!(accepted, Err(UseCaseError::Conflict(_))));
        scene
            .choose(&scene.owner, true, TEXT_VERSION)
            .await
            .unwrap();
        for _ in 0..2 {
            scene.accept(&scene.broker, TEXT_VERSION).await.unwrap();
        }
        assert_eq!(scene.repository.acceptances.lock().unwrap().len(), 1);
        assert!(scene.get(&scene.broker).await.unwrap().accepted);
        assert!(!scene.get(&scene.owner).await.unwrap().accepted);
        let old = scene.accept(&scene.owner, TEXT_VERSION + 1).await;
        assert!(matches!(old, Err(UseCaseError::Conflict(_))));
        let chat = scene.accept(&scene.chat_of_the_owner, TEXT_VERSION).await;
        assert!(matches!(chat, Err(UseCaseError::Forbidden)));
    }
}
