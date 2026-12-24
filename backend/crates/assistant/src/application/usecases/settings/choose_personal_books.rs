use std::sync::Arc;

use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, FINANCE_ENTITY_PREFIX, UseCaseError,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::members::{AssistantMembers, member_of};
use crate::application::repositories::traits::SettingsRepository;
use crate::context::AssistantConfig;
use crate::enterprise::entities::{AssistantStatus, PersonalBooksChoice};

pub struct ChoosePersonalBooksRequest {
    pub enabled: bool,
    pub now: OffsetDateTime,
}

pub struct ChoosePersonalBooksUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    settings_repository: Arc<dyn SettingsRepository>,
}

impl ChoosePersonalBooksUseCase {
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
        request: ChoosePersonalBooksRequest,
    ) -> Result<(), UseCaseError> {
        actor.require_change()?;
        let workspace_id = actor.workspace_id();
        AssistantConfig::require(self.config.as_ref(), workspace_id)?;
        let member = member_of(self.members.as_ref(), actor).await?;
        if !member.is_owner {
            return Err(UseCaseError::Forbidden);
        }
        if request.enabled {
            let latest = self.settings_repository.latest_choice(workspace_id).await?;
            if AssistantStatus::of(latest.as_ref()) != AssistantStatus::On {
                return Err(UseCaseError::Conflict("assistant is off".into()));
            }
        }
        let before = self
            .settings_repository
            .are_personal_books_on(workspace_id, member.id)
            .await?;
        if before == request.enabled {
            return Ok(());
        }
        let choice = PersonalBooksChoice {
            id: Uuid::now_v7(),
            workspace_id,
            member_id: member.id,
            enabled: request.enabled,
            chosen_at: request.now,
        };
        let event = AuditEntry::new(
            actor,
            AuditAction::Updated,
            &format!("{FINANCE_ENTITY_PREFIX}assistant_personal_books"),
            member.id,
            AuditChanges::new().value("enabled", choice.enabled),
        )
        .into_event(workspace_id)?;
        self.settings_repository
            .choose_personal_books(&choice, &event)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::*;
    use crate::application::usecases::settings::get::PersonalBooks;
    use crate::enterprise::entities::TEXT_VERSION;

    #[tokio::test]
    async fn only_the_owner_turns_it_on_and_only_while_the_chat_is_on() {
        let scene = Scene::new();
        let shown = async |actor| scene.get(actor).await.unwrap().personal_books;
        let books = |enabled| {
            Some(PersonalBooks {
                exists: true,
                enabled,
            })
        };
        let early = scene.choose_personal_books(&scene.owner, true).await;
        assert!(matches!(early, Err(UseCaseError::Conflict(_))));
        let turned_on = scene.choose(&scene.owner, true, TEXT_VERSION).await;
        turned_on.unwrap();
        for actor in [&scene.broker, &scene.chat_of_the_owner] {
            let chosen = scene.choose_personal_books(actor, true).await;
            assert!(matches!(chosen, Err(UseCaseError::Forbidden)));
        }
        assert_eq!(shown(&scene.owner).await, books(false));
        for (enabled, changes) in [(true, 1), (true, 1), (false, 2), (true, 3)] {
            let chosen = scene.choose_personal_books(&scene.owner, enabled).await;
            chosen.unwrap();
            assert_eq!(shown(&scene.owner).await, books(enabled));
            assert_eq!(shown(&scene.broker).await, None);
            let events = scene.repository.events.lock().unwrap();
            assert_eq!(events.len(), changes + 1);
            let entity = &events[changes].payload["entity"];
            assert_eq!(entity, "finance.assistant_personal_books");
        }
        let turned_off = scene.choose(&scene.owner, false, TEXT_VERSION).await;
        turned_off.unwrap();
        assert_eq!(shown(&scene.owner).await, books(false));
        let chosen = scene.choose_personal_books(&scene.owner, false).await;
        chosen.unwrap();
        let turned_on = scene.choose(&scene.owner, true, TEXT_VERSION).await;
        turned_on.unwrap();
        assert_eq!(shown(&scene.owner).await, books(false));
    }
}
