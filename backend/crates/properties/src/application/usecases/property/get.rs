use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, PropertyDetails, READ};

pub struct GetPropertyRequest {
    pub id: Uuid,
}

pub struct GetPropertyResponse {
    pub data: PropertyDetails,
}

pub struct GetPropertyUseCase {
    desk: PropertyDesk,
}

impl GetPropertyUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPropertyRequest,
    ) -> Result<GetPropertyResponse, UseCaseError> {
        actor.require(READ)?;

        let data = self.desk.details(actor, request.id).await?;
        Ok(GetPropertyResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn everyone_with_access_reads_it_and_nobody_of_another_account() {
        let scene = Scene::new();
        let id = scene.registered().await;
        for (actor, can_manage) in [(&scene.owner, true), (&scene.broker, false)] {
            let details = scene.get(actor, id).await.unwrap();
            assert_eq!(details.can_manage, can_manage);
            assert!(details.shows_private_notes);
        }
        let reader = scene.member("Leitora", &[READ]);
        assert!(!scene.get(&reader, id).await.unwrap().shows_private_notes);
        assert_eq!(status(scene.get(&scene.finance, id).await), 403);
        assert_eq!(status(scene.get(&scene.stranger, id).await), 404);
        assert_eq!(status(scene.get(&scene.owner, Uuid::now_v7()).await), 404);
    }
}
