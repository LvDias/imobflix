use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{DevelopmentDesk, DevelopmentDetails};
use crate::application::usecases::property::READ;

pub struct GetDevelopmentRequest {
    pub id: Uuid,
}

pub struct GetDevelopmentResponse {
    pub data: DevelopmentDetails,
}

pub struct GetDevelopmentUseCase {
    desk: DevelopmentDesk,
}

impl GetDevelopmentUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDevelopmentRequest,
    ) -> Result<GetDevelopmentResponse, UseCaseError> {
        actor.require(READ)?;

        let data = self.desk.details(actor, request.id).await?;
        Ok(GetDevelopmentResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn the_notes_are_only_of_who_may_write() {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        let reader = scene.member("Leitora", &[READ]);
        for (actor, notes, manages) in [
            (&scene.owner, true, true),
            (&scene.broker, true, false),
            (&reader, false, false),
        ] {
            let found = scene.get(actor, id).await.unwrap();
            assert_eq!(
                (found.shows_private_notes, found.can_manage),
                (notes, manages)
            );
        }
        for (actor, expected) in [(&scene.stranger, 404), (&scene.finance, 403)] {
            assert_eq!(status(scene.get(actor, id).await), expected);
        }
    }
}
