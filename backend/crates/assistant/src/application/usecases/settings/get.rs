use std::sync::Arc;

use shared_kernel::{Actor, PageRequest, UseCaseError, clock};
use time::OffsetDateTime;

use crate::application::members::{AssistantMembers, member_of};
use crate::application::records::AssistantRecords;
use crate::application::repositories::traits::{
    ConversationRepository, SettingsRepository, SpendRepository, Writer,
};
use crate::context::AssistantConfig;
use crate::enterprise::entities::{AssistantStatus, TEXT_VERSION};

pub struct GetSettingsRequest {
    pub now: OffsetDateTime,
}

#[derive(Debug, PartialEq)]
pub struct Enabled {
    pub at: OffsetDateTime,
    pub by_name: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct PersonalBooks {
    pub exists: bool,
    pub enabled: bool,
}

/// `enabled`, `personal_books` and `used_percent` are only for the owner.
#[derive(Debug, PartialEq)]
pub struct Settings {
    pub status: AssistantStatus,
    pub accepted: bool,
    pub can_manage: bool,
    pub has_conversations: bool,
    pub enabled: Option<Enabled>,
    pub personal_books: Option<PersonalBooks>,
    pub used_percent: Option<i32>,
}

pub struct GetSettingsResponse {
    pub data: Settings,
}

pub struct GetSettingsUseCase {
    config: Option<AssistantConfig>,
    members: Arc<dyn AssistantMembers>,
    settings_repository: Arc<dyn SettingsRepository>,
    records: Arc<dyn AssistantRecords>,
    conversation_repository: Arc<dyn ConversationRepository>,
    spend_repository: Arc<dyn SpendRepository>,
}

impl GetSettingsUseCase {
    pub fn new(
        config: Option<AssistantConfig>,
        members: Arc<dyn AssistantMembers>,
        settings_repository: Arc<dyn SettingsRepository>,
        records: Arc<dyn AssistantRecords>,
        conversation_repository: Arc<dyn ConversationRepository>,
        spend_repository: Arc<dyn SpendRepository>,
    ) -> Self {
        Self {
            config,
            members,
            settings_repository,
            records,
            conversation_repository,
            spend_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetSettingsRequest,
    ) -> Result<GetSettingsResponse, UseCaseError> {
        let workspace_id = actor.workspace_id();
        let config = AssistantConfig::require(self.config.as_ref(), workspace_id)?;
        let member = member_of(self.members.as_ref(), actor).await?;
        let latest = self.settings_repository.latest_choice(workspace_id).await?;
        let accepted = self
            .settings_repository
            .has_accepted(workspace_id, member.id, TEXT_VERSION)
            .await?;
        let writer = Writer {
            workspace_id,
            member_id: member.id,
        };
        let one = PageRequest::new(None, Some(1))?;
        let (_, conversations) = self.conversation_repository.list(writer, one).await?;
        let status = AssistantStatus::of(latest.as_ref());
        let mut settings = Settings {
            status,
            accepted,
            can_manage: member.is_owner,
            has_conversations: conversations > 0,
            enabled: None,
            personal_books: None,
            used_percent: None,
        };
        if member.is_owner {
            if let Some(choice) = latest.filter(|_| status == AssistantStatus::On) {
                let members = self.members.list(workspace_id).await?;
                let mut members = members.into_iter();
                let by = members.find(|member| member.id == choice.member_id);
                settings.enabled = Some(Enabled {
                    at: choice.chosen_at,
                    by_name: by.map(|member| member.name),
                });
            }
            settings.personal_books = Some(PersonalBooks {
                exists: self.records.has_personal_book(actor).await?,
                enabled: self
                    .settings_repository
                    .are_personal_books_on(workspace_id, member.id)
                    .await?,
            });
            let today = clock::business_date(request.now);
            let spent = self.spend_repository.account_spend(workspace_id, today);
            settings.used_percent = Some(config.ceilings.percent_of_account(spent.await?));
        }
        Ok(GetSettingsResponse { data: settings })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::*;
    use crate::context::Workspaces;
    use crate::enterprise::entities::{Ceilings, ModelCall};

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
                has_conversations: false,
                enabled: None,
                personal_books: Some(PersonalBooks {
                    exists: true,
                    enabled: false,
                }),
                used_percent: Some(0),
            }
        );
        assert!(!scene.get(&scene.broker).await.unwrap().can_manage);
    }

    #[tokio::test]
    async fn only_the_owner_sees_the_percentage_and_it_is_of_this_account() {
        let scene = Scene::new();
        let account = scene.owner.workspace_id();
        for (workspace_id, spent) in [(account, 250_000), (uuid::Uuid::now_v7(), 700_000)] {
            let call = ModelCall {
                id: uuid::Uuid::now_v7(),
                workspace_id,
                user_id: scene.owner.user_id(),
                answer_id: uuid::Uuid::now_v7(),
                model: "invented-model",
                reserved: spent,
                started_at: clock::now(),
            };
            scene.spend.calls.lock().unwrap().push((call, None));
        }
        let owner = scene.get(&scene.owner).await.unwrap();
        assert_eq!(owner.used_percent, Some(25));
        let broker = scene.get(&scene.broker).await.unwrap();
        assert_eq!(broker.used_percent, None);
    }

    #[tokio::test]
    async fn only_the_owner_sees_who_turned_it_on_and_when() {
        let scene = Scene::new();
        let chosen = scene.choose(&scene.owner, true, TEXT_VERSION).await;
        chosen.unwrap();
        let by_name = async || {
            let shown = scene.get(&scene.owner).await.unwrap().enabled.unwrap();
            assert_eq!(
                shown.at,
                scene.repository.choices.lock().unwrap()[0].chosen_at
            );
            shown.by_name
        };
        assert_eq!(by_name().await.as_deref(), Some("Pessoa Inventada"));
        assert_eq!(scene.get(&scene.broker).await.unwrap().enabled, None);
        scene.repository.choices.lock().unwrap()[0].member_id = uuid::Uuid::now_v7();
        assert_eq!(by_name().await, None);
    }

    #[tokio::test]
    async fn does_not_exist_without_the_key_or_out_of_the_list() {
        let other = Workspaces::Only(vec![uuid::Uuid::now_v7()]);
        for config in [
            None,
            Some(AssistantConfig {
                workspaces: other,
                ceilings: Ceilings::ROOMY,
            }),
        ] {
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
