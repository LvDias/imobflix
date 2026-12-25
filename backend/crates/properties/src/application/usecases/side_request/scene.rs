use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::accept::{AcceptSideRequestRequest, AcceptSideRequestUseCase};
use super::close::{CloseSideRequestRequest, CloseSideRequestUseCase, Closing};
use super::list::{ListSideRequestsRequest, ListSideRequestsResponse, ListSideRequestsUseCase};
use super::open::{OpenSideRequestRequest, OpenSideRequestUseCase};
use super::{SideRequestDesk, SideRequestDetails};
use crate::application::repositories::fakes::{
    InMemoryPropertyRepository, InMemorySideRequestRepository,
};
use crate::application::usecases::property::scene::Scene as PropertyScene;
pub use crate::application::usecases::property::scene::status;
use crate::application::usecases::property::{MANAGE, READ, READ_DOCUMENTS, WRITE};
use crate::enterprise::entities::Listing;
use crate::enterprise::value_objects::BelongsTo;
use crate::test_support::actor;

const BROKER: [&str; 3] = [READ, WRITE, READ_DOCUMENTS];

pub struct Scene {
    scene: PropertyScene,
    desk: SideRequestDesk,
    pub properties: Arc<InMemoryPropertyRepository>,
    pub ana: Actor,
    pub bia: Actor,
    pub caio: Actor,
    pub assistant: Actor,
    pub finance: Actor,
    pub elsewhere: Actor,
    pub individual: Actor,
}

impl Scene {
    pub async fn new() -> Self {
        let scene = PropertyScene::new();
        let owner = [READ, WRITE, MANAGE, READ_DOCUMENTS];
        let properties = scene.properties.clone();
        Self {
            desk: SideRequestDesk {
                property_desk: scene.desk(),
                side_request_repository: Arc::new(InMemorySideRequestRepository::new(
                    properties.clone(),
                )),
                member_directory: scene.member_directory(),
            },
            properties,
            ana: scene.in_agency("Ana", &owner).await,
            bia: scene.in_agency("Bia", &BROKER).await,
            caio: scene.in_agency("Caio", &BROKER).await,
            assistant: scene.in_agency("Assistente", &[READ, WRITE]).await,
            finance: scene.in_agency("Financeiro", &[]).await,
            elsewhere: actor(Uuid::now_v7(), &owner).in_agency(Uuid::now_v7()),
            individual: actor(Uuid::now_v7(), &owner),
            scene,
        }
    }

    pub async fn property(&self, captor: &Actor, side: BelongsTo) -> Uuid {
        let created = self.scene.register_for(captor, Some(side)).await.unwrap();
        created.stored.property.record().id
    }

    pub async fn listing(&self, property_id: Uuid) -> Listing {
        let found = self.scene.get(&self.ana, property_id).await.unwrap();
        found.stored.property.record().listing.clone().unwrap()
    }

    pub async fn open(
        &self,
        who: &Actor,
        property_id: Uuid,
        belongs_to: BelongsTo,
    ) -> Result<SideRequestDetails, UseCaseError> {
        let request = OpenSideRequestRequest {
            property_id,
            belongs_to,
        };
        let use_case = OpenSideRequestUseCase::new(self.desk.clone());
        Ok(use_case.handle(who, request).await?.data)
    }

    pub async fn accept(
        &self,
        who: &Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<SideRequestDetails, UseCaseError> {
        let request = AcceptSideRequestRequest { property_id, id };
        let use_case = AcceptSideRequestUseCase::new(self.desk.clone());
        Ok(use_case.handle(who, request).await?.data)
    }

    pub async fn close(
        &self,
        who: &Actor,
        property_id: Uuid,
        id: Uuid,
        closing: Closing,
    ) -> Result<SideRequestDetails, UseCaseError> {
        let request = CloseSideRequestRequest {
            property_id,
            id,
            closing,
        };
        let use_case = CloseSideRequestUseCase::new(self.desk.clone());
        Ok(use_case.handle(who, request).await?.data)
    }

    pub async fn list(
        &self,
        who: &Actor,
        request: ListSideRequestsRequest,
    ) -> Result<ListSideRequestsResponse, UseCaseError> {
        let use_case = ListSideRequestsUseCase::new(self.desk.clone());
        use_case.handle(who, request).await
    }
}
