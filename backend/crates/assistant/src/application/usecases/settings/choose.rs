use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::require_current_text;
use crate::application::members::{AssistantMembers, member_of};
use crate::application::repositories::traits::SettingsRepository;
use crate::context::AssistantConfig;
use crate::enterprise::entities::{AccountChoice, AssistantStatus, TEXT_VERSION};

pub struct ChooseSettingsRequest {
    pub enabled: bool,
    pub text_version: i16,
    pub now: OffsetDateTime,
}

pub struct ChooseSettingsUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    settings_repository: Arc<dyn SettingsRepository>,
}

impl ChooseSettingsUseCase {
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
        request: ChooseSettingsRequest,
    ) -> Result<(), UseCaseError> {
        actor.require_change()?;
        let workspace_id = actor.workspace_id();
        AssistantConfig::require(self.config.as_ref(), workspace_id)?;
        let member = member_of(self.members.as_ref(), actor).await?;
        if !member.is_owner {
            return Err(UseCaseError::Forbidden);
        }
        if request.enabled {
            require_current_text(request.text_version)?;
        }
        let latest = self.settings_repository.latest_choice(workspace_id).await?;
        let before = AssistantStatus::of(latest.as_ref());
        let after = if request.enabled {
            AssistantStatus::On
        } else {
            AssistantStatus::Off
        };
        if before != after {
            let last_accepted = latest.map_or(TEXT_VERSION, |choice| choice.text_version);
            let choice = AccountChoice {
                id: Uuid::now_v7(),
                workspace_id,
                member_id: member.id,
                enabled: request.enabled,
                text_version: if request.enabled {
                    TEXT_VERSION
                } else {
                    last_accepted
                },
                chosen_at: request.now,
            };
            let changes = AuditChanges::new()
                .value("enabled", choice.enabled)
                .value("text_version", choice.text_version);
            let event = AuditEntry::new(
                actor,
                AuditAction::Updated,
                "assistant.settings",
                workspace_id,
                changes,
            )
            .into_event(workspace_id)?;
            self.settings_repository.choose(&choice, &event).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::*;

    #[tokio::test]
    async fn the_owner_turns_it_on_and_off_with_a_record_of_each_change() {
        let scene = Scene::new();
        for (enabled, status, changes) in [
            (true, AssistantStatus::On, 1),
            (true, AssistantStatus::On, 1),
            (false, AssistantStatus::Off, 2),
            (true, AssistantStatus::On, 3),
        ] {
            let chosen = scene.choose(&scene.owner, enabled, TEXT_VERSION).await;
            chosen.unwrap();
            assert_eq!(scene.get(&scene.broker).await.unwrap().status, status);
            assert_eq!(scene.repository.events.lock().unwrap().len(), changes);
        }
        let choices = scene.repository.choices.lock().unwrap();
        assert_eq!(choices[0].text_version, TEXT_VERSION);
    }

    #[tokio::test]
    async fn nobody_else_turns_it_on_nor_does_the_chat() {
        let scene = Scene::new();
        for actor in [&scene.broker, &scene.chat_of_the_owner] {
            let chosen = scene.choose(actor, true, TEXT_VERSION).await;
            assert!(matches!(chosen, Err(UseCaseError::Forbidden)));
        }
        assert!(scene.repository.choices.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn another_text_does_not_turn_it_on_but_never_stops_turning_it_off() {
        let scene = Scene::new();
        let chosen = scene.choose(&scene.owner, true, TEXT_VERSION + 1).await;
        assert!(matches!(chosen, Err(UseCaseError::Conflict(_))));
        scene
            .choose(&scene.owner, true, TEXT_VERSION)
            .await
            .unwrap();
        let chosen = scene.choose(&scene.owner, false, TEXT_VERSION + 1).await;
        chosen.unwrap();
        let settings = scene.get(&scene.owner).await.unwrap();
        assert_eq!(settings.status, AssistantStatus::Off);
    }

    #[tokio::test]
    async fn turning_off_never_says_that_an_unread_text_was_accepted() {
        let scene = Scene::new();
        let choose = async |enabled| scene.choose(&scene.owner, enabled, TEXT_VERSION).await;
        choose(true).await.unwrap();
        scene.repository.choices.lock().unwrap()[0].text_version = TEXT_VERSION + 1;
        choose(false).await.unwrap();
        let choices = scene.repository.choices.lock().unwrap();
        assert!(!choices[1].enabled);
        assert_eq!(choices[1].text_version, TEXT_VERSION + 1);
        let events = scene.repository.events.lock().unwrap();
        assert_eq!(
            events[1].payload["changes"]["text_version"],
            TEXT_VERSION + 1
        );
    }

    #[tokio::test]
    async fn a_new_text_stops_the_chat_until_the_owner_accepts_it() {
        let scene = Scene::new();
        scene
            .choose(&scene.owner, true, TEXT_VERSION)
            .await
            .unwrap();
        scene.repository.choices.lock().unwrap()[0].text_version = TEXT_VERSION + 1;
        let settings = scene.get(&scene.broker).await.unwrap();
        assert_eq!(settings.status, AssistantStatus::NewText);
        let accepted = scene.accept(&scene.broker, TEXT_VERSION).await;
        assert!(matches!(accepted, Err(UseCaseError::Conflict(_))));
        scene
            .choose(&scene.owner, true, TEXT_VERSION)
            .await
            .unwrap();
        let settings = scene.get(&scene.broker).await.unwrap();
        assert_eq!(settings.status, AssistantStatus::On);
    }
}
