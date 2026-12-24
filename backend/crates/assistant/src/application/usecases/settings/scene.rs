use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError, clock};
use uuid::Uuid;

use super::accept::{AcceptTextRequest, AcceptTextUseCase};
use super::choose::{ChooseSettingsRequest, ChooseSettingsUseCase};
use super::choose_personal_books::{ChoosePersonalBooksRequest, ChoosePersonalBooksUseCase};
use super::get::{GetSettingsRequest, GetSettingsUseCase, Settings};
use crate::application::members::{AssistantMember, FixedMembers};
use crate::application::records::FixedRecords;
use crate::application::repositories::fakes::{
    InMemoryConversationRepository, InMemorySettingsRepository, InMemorySpendRepository,
};
use crate::context::{AssistantConfig, Workspaces};
use crate::enterprise::entities::Ceilings;

pub struct Scene {
    pub config: Option<AssistantConfig>,
    pub owner: Actor,
    pub broker: Actor,
    pub chat_of_the_owner: Actor,
    pub repository: Arc<InMemorySettingsRepository>,
    pub spend: Arc<InMemorySpendRepository>,
    members: Arc<FixedMembers>,
}

impl Scene {
    pub fn new() -> Self {
        let workspace_id = Uuid::now_v7();
        let members = [true, false].map(|is_owner| AssistantMember {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            name: "Pessoa Inventada".into(),
            is_owner,
        });
        let actor =
            |user_id: Uuid, channel: Channel| Actor::new(user_id, workspace_id, vec![], channel);
        Self {
            config: Some(AssistantConfig {
                workspaces: Workspaces::Only(vec![workspace_id]),
                ceilings: Ceilings::ROOMY,
            }),
            owner: actor(members[0].user_id, Channel::Web),
            broker: actor(members[1].user_id, Channel::Web),
            chat_of_the_owner: actor(members[0].user_id, Channel::Assistant),
            repository: Arc::default(),
            spend: Arc::default(),
            members: Arc::new(FixedMembers(members.to_vec())),
        }
    }

    pub async fn get(&self, actor: &Actor) -> Result<Settings, UseCaseError> {
        let use_case = GetSettingsUseCase::new(
            self.config.clone(),
            self.members.clone(),
            self.repository.clone(),
            Arc::new(FixedRecords(Default::default())),
            Arc::new(InMemoryConversationRepository::default()),
            self.spend.clone(),
        );
        let request = GetSettingsRequest { now: clock::now() };
        let response = use_case.handle(actor, request).await?;
        Ok(response.data)
    }

    pub async fn choose(
        &self,
        actor: &Actor,
        enabled: bool,
        text_version: i16,
    ) -> Result<(), UseCaseError> {
        let use_case = ChooseSettingsUseCase::new(
            self.config.clone(),
            self.members.clone(),
            self.repository.clone(),
        );
        let request = ChooseSettingsRequest {
            enabled,
            text_version,
            now: clock::now(),
        };
        use_case.handle(actor, request).await
    }

    pub async fn choose_personal_books(
        &self,
        actor: &Actor,
        enabled: bool,
    ) -> Result<(), UseCaseError> {
        let use_case = ChoosePersonalBooksUseCase::new(
            self.config.clone(),
            self.members.clone(),
            self.repository.clone(),
        );
        let now = clock::now();
        let request = ChoosePersonalBooksRequest { enabled, now };
        use_case.handle(actor, request).await
    }

    pub async fn accept(&self, actor: &Actor, text_version: i16) -> Result<(), UseCaseError> {
        let use_case = AcceptTextUseCase::new(
            self.config.clone(),
            self.members.clone(),
            self.repository.clone(),
        );
        let request = AcceptTextRequest {
            text_version,
            now: clock::now(),
        };
        use_case.handle(actor, request).await
    }
}
