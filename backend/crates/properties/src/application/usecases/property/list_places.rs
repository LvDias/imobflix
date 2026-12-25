use shared_kernel::{Actor, UseCaseError};

use super::{PropertyDesk, READ};
use crate::application::repositories::traits::StatePlaces;
use crate::application::scope::{Access, Scope};

pub struct ListPlacesResponse {
    pub data: Vec<StatePlaces>,
}

pub struct ListPlacesUseCase {
    desk: PropertyDesk,
}

impl ListPlacesUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListPlacesResponse, UseCaseError> {
        actor.require(READ)?;

        let places = self
            .desk
            .property_repository
            .list_places(Scope::from(actor).seen(Access::Overview));
        Ok(ListPlacesResponse {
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
        scene.registered().await;
        let use_case = ListPlacesUseCase::new(scene.desk());
        let places = use_case.handle(&scene.broker).await.unwrap().data;
        assert_eq!(places[0].districts, ["Setor Bueno"]);
        assert!(
            use_case
                .handle(&scene.stranger)
                .await
                .unwrap()
                .data
                .is_empty()
        );
        assert_eq!(status(use_case.handle(&scene.finance).await), 403);
    }
}
