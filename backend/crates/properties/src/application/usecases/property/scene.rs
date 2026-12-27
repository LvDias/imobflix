use std::sync::Arc;

use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use super::changes::PropertyChanges;
use super::get::{GetPropertyRequest, GetPropertyUseCase};
use super::get_overview::{
    GetPropertyOverviewRequest, GetPropertyOverviewResponse, GetPropertyOverviewUseCase,
};
use super::list_history::{ListPropertyHistoryRequest, ListPropertyHistoryUseCase};
use super::list_price_changes::{ListPriceChangesRequest, ListPriceChangesUseCase};
use super::list_removed::{ListRemovedPropertiesRequest, ListRemovedPropertiesUseCase};
use super::register::{RegisterPropertyRequest, RegisterPropertyUseCase};
use super::remove::{RemovePropertyRequest, RemovePropertyUseCase};
use super::restore::{RestorePropertyRequest, RestorePropertyUseCase};
use super::set_status::{SetPropertyStatusRequest, SetPropertyStatusUseCase};
use super::update::{UpdatePropertyRequest, UpdatePropertyUseCase};
use super::{MANAGE, PropertyDesk, PropertyDetails, READ, WRITE};
use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryOwnerDirectory};
use crate::application::ports::{Member, MemberDirectory};
use crate::application::repositories::fakes::InMemoryPropertyRepository;
use crate::application::repositories::traits::{HistoryEvent, PricedLine};
use crate::application::usecases::owner::{OwnerDesk, READ_CUSTOMERS};
use crate::enterprise::value_objects::{BelongsTo, Category, Purpose, Status};
use crate::test_support::actor;

pub struct Scene {
    pub properties: Arc<InMemoryPropertyRepository>,
    members: Arc<InMemoryMemberDirectory>,
    pub owners: Arc<InMemoryOwnerDirectory>,
    pub owner: Actor,
    pub broker: Actor,
    pub finance: Actor,
    pub stranger: Actor,
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.err().unwrap().status().as_u16()
}

fn joined(
    members: &InMemoryMemberDirectory,
    workspace_id: Uuid,
    name: &str,
    permissions: &[&str],
) -> Actor {
    let actor = actor(workspace_id, permissions);
    let member = Member {
        id: Uuid::now_v7(),
        user_id: actor.user_id(),
        name: name.into(),
    };
    members.allow(member.id, permissions);
    members.add(workspace_id, member);
    actor
}

impl Scene {
    pub fn new() -> Self {
        let members = Arc::new(InMemoryMemberDirectory::default());
        let workspace_id = Uuid::now_v7();
        let everything = [READ, WRITE, MANAGE, READ_CUSTOMERS];
        Self {
            properties: Arc::new(InMemoryPropertyRepository::default()),
            owner: joined(&members, workspace_id, "Titular", &everything),
            broker: joined(
                &members,
                workspace_id,
                "Corretora",
                &[READ, WRITE, READ_CUSTOMERS],
            ),
            finance: joined(&members, workspace_id, "Financeiro", &[]),
            stranger: joined(&members, Uuid::now_v7(), "Outra conta", &everything),
            members,
            owners: Arc::default(),
        }
    }

    pub fn member(&self, name: &str, permissions: &[&str]) -> Actor {
        joined(&self.members, self.owner.workspace_id(), name, permissions)
    }

    pub async fn in_agency(&self, name: &str, permissions: &[&str]) -> Actor {
        let actor = self.member(name, permissions);
        let member_id = self.desk().member_id(&actor).await.unwrap();
        actor.in_agency(member_id)
    }

    pub async fn leaves(&self, actor: &Actor) {
        let members = self
            .members
            .list_active(actor.workspace_id())
            .await
            .unwrap();
        let mut found = members
            .iter()
            .filter(|member| member.user_id == actor.user_id());
        self.members.remove(found.next().unwrap().id);
    }

    pub fn desk(&self) -> PropertyDesk {
        PropertyDesk::new(self.properties.clone(), self.members.clone())
    }

    pub fn member_directory(&self) -> Arc<InMemoryMemberDirectory> {
        self.members.clone()
    }

    pub fn owner_desk(&self) -> OwnerDesk {
        OwnerDesk {
            property_desk: self.desk(),
            owner_repository: self.properties.clone(),
            owner_directory: self.owners.clone(),
        }
    }

    pub async fn registered(&self) -> Uuid {
        let created = self.register(&self.owner, PropertyChanges::default()).await;
        created.unwrap().stored.property.record().id
    }

    pub async fn register(
        &self,
        actor: &Actor,
        changes: PropertyChanges,
    ) -> Result<PropertyDetails, UseCaseError> {
        self.register_as(actor, Uuid::now_v7(), None, changes).await
    }

    pub async fn act(
        &self,
        actor: &Actor,
        action_id: Uuid,
    ) -> Result<PropertyDetails, UseCaseError> {
        let changes = PropertyChanges::default();
        self.register_as(actor, action_id, None, changes).await
    }

    pub async fn register_for(
        &self,
        actor: &Actor,
        belongs_to: Option<BelongsTo>,
    ) -> Result<PropertyDetails, UseCaseError> {
        self.register_with(actor, belongs_to, PropertyChanges::default())
            .await
    }

    pub async fn register_with(
        &self,
        actor: &Actor,
        belongs_to: Option<BelongsTo>,
        changes: PropertyChanges,
    ) -> Result<PropertyDetails, UseCaseError> {
        self.register_as(actor, Uuid::now_v7(), belongs_to, changes)
            .await
    }

    pub async fn overview(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<GetPropertyOverviewResponse, UseCaseError> {
        let use_case = GetPropertyOverviewUseCase::new(self.desk());
        use_case
            .handle(actor, GetPropertyOverviewRequest { id })
            .await
    }

    pub async fn register_as(
        &self,
        actor: &Actor,
        action_id: Uuid,
        belongs_to: Option<BelongsTo>,
        changes: PropertyChanges,
    ) -> Result<PropertyDetails, UseCaseError> {
        let request = RegisterPropertyRequest {
            action_id,
            purpose: Purpose::Sale,
            category: Category::Apartment,
            belongs_to,
            place: ["GO", "Goiânia", "Setor Bueno"].map(String::from),
            changes,
        };
        let use_case = RegisterPropertyUseCase::new(self.desk());
        let response = use_case.handle(actor, request);
        Ok(response.await?.data)
    }

    pub async fn get(&self, actor: &Actor, id: Uuid) -> Result<PropertyDetails, UseCaseError> {
        let use_case = GetPropertyUseCase::new(self.desk());
        let response = use_case.handle(actor, GetPropertyRequest { id }).await?;
        Ok(response.data)
    }

    pub async fn update(
        &self,
        actor: &Actor,
        id: Uuid,
        version: i64,
        changes: PropertyChanges,
    ) -> Result<PropertyDetails, UseCaseError> {
        let request = UpdatePropertyRequest {
            id,
            version,
            accepts_loss: false,
            changes,
        };
        let use_case = UpdatePropertyUseCase::new(self.desk());
        let response = use_case.handle(actor, request);
        Ok(response.await?.data)
    }

    pub async fn set_status(
        &self,
        actor: &Actor,
        id: Uuid,
        version: i64,
        status: Status,
    ) -> Result<PropertyDetails, UseCaseError> {
        let request = SetPropertyStatusRequest {
            id,
            version,
            status,
        };
        let use_case = SetPropertyStatusUseCase::new(self.desk());
        let response = use_case.handle(actor, request);
        Ok(response.await?.data)
    }

    pub async fn remove(&self, actor: &Actor, id: Uuid, version: i64) -> Result<(), UseCaseError> {
        let request = RemovePropertyRequest {
            id,
            version: Some(version),
        };
        RemovePropertyUseCase::new(self.desk())
            .handle(actor, request)
            .await
    }

    pub async fn restore(&self, actor: &Actor, id: Uuid) -> Result<PropertyDetails, UseCaseError> {
        let use_case = RestorePropertyUseCase::new(self.desk());
        let response = use_case
            .handle(actor, RestorePropertyRequest { id })
            .await?;
        Ok(response.data)
    }

    pub async fn removed(&self, actor: &Actor) -> Vec<Uuid> {
        let request = ListRemovedPropertiesRequest {
            page: PageRequest::default(),
        };
        let use_case = ListRemovedPropertiesUseCase::new(self.desk());
        let response = use_case.handle(actor, request);
        let removed = response.await.unwrap().data;
        removed.iter().map(|(property, _)| property.id).collect()
    }

    pub async fn price_changes(&self, id: Uuid) -> Vec<(PricedLine, Option<String>)> {
        let request = ListPriceChangesRequest {
            id,
            page: PageRequest::default(),
        };
        let use_case = ListPriceChangesUseCase::new(self.desk());
        let response = use_case.handle(&self.owner, request);
        response.await.unwrap().data
    }

    pub async fn history(&self, id: Uuid) -> Vec<HistoryEvent> {
        let request = ListPropertyHistoryRequest {
            id,
            page: PageRequest::default(),
        };
        let use_case = ListPropertyHistoryUseCase::new(self.desk(), self.owners.clone());
        let response = use_case.handle(&self.owner, request);
        let lines = response.await.unwrap().data;
        lines.into_iter().map(|(line, _)| line.event).collect()
    }
}
