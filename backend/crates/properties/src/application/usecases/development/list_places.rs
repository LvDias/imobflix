use shared_kernel::{Actor, UseCaseError};

use super::DevelopmentDesk;
use crate::application::repositories::traits::StatePlaces;
use crate::application::usecases::property::READ;

pub struct ListDevelopmentPlacesResponse {
    pub data: Vec<StatePlaces>,
}

pub struct ListDevelopmentPlacesUseCase {
    desk: DevelopmentDesk,
}

impl ListDevelopmentPlacesUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
    ) -> Result<ListDevelopmentPlacesResponse, UseCaseError> {
        actor.require(READ)?;

        let places = self
            .desk
            .development_repository
            .list_places(actor.workspace_id());
        Ok(ListDevelopmentPlacesResponse {
            data: places.await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn only_the_places_of_the_account_are_listed() {
        let scene = Scene::new();
        scene.registered(&scene.owner).await;
        let use_case = ListDevelopmentPlacesUseCase::new(scene.desk());
        let places = use_case.handle(&scene.broker).await.unwrap().data;
        assert_eq!(places[0].districts, ["Setor Bueno"]);
        let elsewhere = use_case.handle(&scene.stranger).await.unwrap().data;
        assert!(elsewhere.is_empty());
        assert_eq!(status(use_case.handle(&scene.finance).await), 403);
    }
}
