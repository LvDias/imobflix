use std::sync::Arc;

use shared_kernel::{Actor, InMemoryStorage, PageRequest, UseCaseError};
use uuid::Uuid;

use super::changes::DevelopmentChanges;
use super::get::{GetDevelopmentRequest, GetDevelopmentUseCase};
use super::list_developers::{ListDevelopersRequest, ListDevelopersUseCase};
use super::list_history::{ListDevelopmentHistoryRequest, ListDevelopmentHistoryUseCase};
use super::list_removed::{ListRemovedDevelopmentsRequest, ListRemovedDevelopmentsUseCase};
use super::register::{RegisterDevelopmentRequest, RegisterDevelopmentUseCase};
use super::remove::{RemoveDevelopmentRequest, RemoveDevelopmentUseCase};
use super::restore::{RestoreDevelopmentRequest, RestoreDevelopmentUseCase};
use super::update::{UpdateDevelopmentRequest, UpdateDevelopmentUseCase};
use super::{DevelopmentAttempt, DevelopmentDesk, DevelopmentDetails};
use crate::application::repositories::fakes::InMemoryDevelopmentRepository;
use crate::application::repositories::traits::{
    DevelopmentEvent, DevelopmentFilter, DevelopmentSort,
};
use crate::application::usecases::property::scene;
pub use crate::application::usecases::property::scene::status;
use crate::enterprise::entities::DevelopmentData;
use crate::test_support::tower;

pub struct Scene {
    pub developments: Arc<InMemoryDevelopmentRepository>,
    pub people: scene::Scene,
    pub owner: Actor,
    pub broker: Actor,
    pub finance: Actor,
    pub stranger: Actor,
}

pub fn saved(attempt: DevelopmentAttempt) -> DevelopmentDetails {
    match attempt {
        DevelopmentAttempt::Saved(details) => *details,
        DevelopmentAttempt::SameName(same) => panic!("{same:?}"),
    }
}

pub fn everything() -> DevelopmentFilter {
    DevelopmentFilter {
        text: None,
        state: None,
        city: None,
        district: None,
        works: None,
        bedrooms_from: None,
        price_from: None,
        price_to: None,
        sort: DevelopmentSort::Updated,
    }
}

impl Scene {
    pub fn new() -> Self {
        let people = scene::Scene::new();
        Self {
            developments: Arc::default(),
            owner: people.owner.clone(),
            broker: people.broker.clone(),
            finance: people.finance.clone(),
            stranger: people.stranger.clone(),
            people,
        }
    }

    pub fn member(&self, name: &str, permissions: &[&str]) -> Actor {
        self.people.member(name, permissions)
    }

    pub fn desk(&self) -> DevelopmentDesk {
        DevelopmentDesk {
            property_desk: self.people.desk(),
            development_repository: self.developments.clone(),
            floor_plan_repository: self.developments.clone(),
            price_list_repository: self.developments.clone(),
            storage: Arc::new(InMemoryStorage::default()),
        }
    }

    pub async fn registered(&self, actor: &Actor) -> Uuid {
        let sent = self.register_as(actor, Uuid::now_v7(), tower(), true);
        let details = saved(sent.await.unwrap());
        details.stored.development.record().id
    }

    pub async fn register_as(
        &self,
        actor: &Actor,
        action_id: Uuid,
        data: DevelopmentData,
        accepts_same_name: bool,
    ) -> Result<DevelopmentAttempt, UseCaseError> {
        let request = RegisterDevelopmentRequest {
            action_id,
            data,
            accepts_same_name,
        };
        let use_case = RegisterDevelopmentUseCase::new(self.desk());
        let response = use_case.handle(actor, request);
        Ok(response.await?.data)
    }

    pub async fn get(&self, actor: &Actor, id: Uuid) -> Result<DevelopmentDetails, UseCaseError> {
        let use_case = GetDevelopmentUseCase::new(self.desk());
        let response = use_case.handle(actor, GetDevelopmentRequest { id });
        Ok(response.await?.data)
    }

    pub async fn update(
        &self,
        actor: &Actor,
        id: Uuid,
        version: i64,
        changes: DevelopmentChanges,
    ) -> Result<DevelopmentAttempt, UseCaseError> {
        self.save(actor, (id, version), changes, false).await
    }

    pub async fn accept(
        &self,
        actor: &Actor,
        id: Uuid,
        version: i64,
        changes: DevelopmentChanges,
    ) -> Result<DevelopmentAttempt, UseCaseError> {
        self.save(actor, (id, version), changes, true).await
    }

    async fn save(
        &self,
        actor: &Actor,
        (id, version): (Uuid, i64),
        changes: DevelopmentChanges,
        accepts_same_name: bool,
    ) -> Result<DevelopmentAttempt, UseCaseError> {
        let request = UpdateDevelopmentRequest {
            id,
            version,
            changes,
            accepts_same_name,
        };
        let use_case = UpdateDevelopmentUseCase::new(self.desk());
        let response = use_case.handle(actor, request);
        Ok(response.await?.data)
    }

    pub async fn remove(&self, actor: &Actor, id: Uuid, version: i64) -> Result<(), UseCaseError> {
        let use_case = RemoveDevelopmentUseCase::new(self.desk());
        let request = RemoveDevelopmentRequest { id, version };
        use_case.handle(actor, request).await
    }

    pub async fn restore(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<DevelopmentDetails, UseCaseError> {
        let use_case = RestoreDevelopmentUseCase::new(self.desk());
        let response = use_case.handle(actor, RestoreDevelopmentRequest { id });
        Ok(response.await?.data)
    }

    pub async fn removed(&self, actor: &Actor) -> Vec<Uuid> {
        let page = PageRequest::default();
        let use_case = ListRemovedDevelopmentsUseCase::new(self.desk());
        let response = use_case.handle(actor, ListRemovedDevelopmentsRequest { page });
        let removed = response.await.unwrap().data;
        removed.iter().map(|(one, _)| one.id).collect()
    }

    pub async fn history(&self, id: Uuid) -> Vec<DevelopmentEvent> {
        let page = PageRequest::default();
        let use_case = ListDevelopmentHistoryUseCase::new(self.desk());
        let request = ListDevelopmentHistoryRequest { id, page };
        let events = use_case.handle(&self.owner, request).await.unwrap().data;
        events.into_iter().map(|(event, _)| event).collect()
    }

    pub async fn developers(&self, actor: &Actor) -> Vec<String> {
        let page = PageRequest::default();
        let use_case = ListDevelopersUseCase::new(self.desk());
        let request = ListDevelopersRequest { text: None, page };
        let developers = use_case.handle(actor, request).await.unwrap().data;
        developers.into_iter().map(|one| one.name).collect()
    }
}
