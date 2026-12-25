use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{DevelopmentAttempt, DevelopmentDesk, WRITE};
use crate::application::audit;
use crate::enterprise::entities::{Development, DevelopmentData};

pub struct RegisterDevelopmentRequest {
    pub action_id: Uuid,
    pub data: DevelopmentData,
    pub accepts_same_name: bool,
}

pub struct RegisterDevelopmentResponse {
    pub data: DevelopmentAttempt,
}

pub struct RegisterDevelopmentUseCase {
    desk: DevelopmentDesk,
}

impl RegisterDevelopmentUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterDevelopmentRequest,
    ) -> Result<RegisterDevelopmentResponse, UseCaseError> {
        actor.require(WRITE)?;

        let workspace_id = actor.workspace_id();
        let member_id = self.desk.property_desk.member_id(actor).await?;
        let repository = &self.desk.development_repository;
        let development = Development::new(workspace_id, member_id, request.data)?;
        // Before the question about the name, which the first one would answer for itself.
        let repeated = repository.find_action(workspace_id, member_id, request.action_id);
        let id = match repeated.await? {
            Some(id) => id,
            None => {
                if !request.accepts_same_name
                    && let Some(same) = repository.find_same_name(&development).await?
                {
                    let data = DevelopmentAttempt::SameName(same);
                    return Ok(RegisterDevelopmentResponse { data });
                }
                let audit = audit::development_registered(actor, &development)?;
                repository
                    .register(&development, request.action_id, audit)
                    .await?
            }
        };
        let details = self.desk.details(actor, id).await?;
        let data = DevelopmentAttempt::Saved(Box::new(details));
        Ok(RegisterDevelopmentResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, saved, status};
    use super::*;
    use crate::test_support::tower;

    #[tokio::test]
    async fn a_repetition_answers_the_first_one_and_never_asks_about_its_own_name() {
        let scene = Scene::new();
        let action_id = Uuid::now_v7();
        let send = |actor| scene.register_as(actor, action_id, tower(), false);
        let first = saved(send(&scene.owner).await.unwrap());
        let again = saved(send(&scene.owner).await.unwrap());
        assert_eq!(again.stored, first.stored);
        // The same key of somebody else of the account says nothing of the first one.
        assert_eq!(status(send(&scene.broker).await), 404);
        let elsewhere = saved(send(&scene.stranger).await.unwrap());
        assert_ne!(
            elsewhere.stored.development.record().id,
            first.stored.development.record().id
        );
        assert_eq!(status(send(&scene.finance).await), 403);
        assert_eq!(scene.developments.events().len(), 2);
    }

    #[tokio::test]
    async fn the_same_name_in_the_city_asks_and_is_registered_when_accepted() {
        let scene = Scene::new();
        let first = scene.registered(&scene.owner).await;
        let mut same = tower();
        same.name = "RESIDENCIAL INVENTADO".into();
        same.district = "Centro".into();
        let send =
            |accepts| scene.register_as(&scene.broker, Uuid::now_v7(), same.clone(), accepts);
        match send(false).await.unwrap() {
            DevelopmentAttempt::SameName(found) => assert_eq!(found.id, first),
            DevelopmentAttempt::Saved(_) => panic!("it did not ask"),
        }
        saved(send(true).await.unwrap());

        let mut in_another_city = tower();
        in_another_city.city = "Anápolis".into();
        let sent = scene.register_as(&scene.owner, Uuid::now_v7(), in_another_city, false);
        saved(sent.await.unwrap());
    }

    #[tokio::test]
    async fn a_removed_one_with_the_same_name_does_not_ask() {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        scene.remove(&scene.owner, id, 1).await.unwrap();
        let sent = scene.register_as(&scene.owner, Uuid::now_v7(), tower(), false);
        saved(sent.await.unwrap());
    }

    #[tokio::test]
    async fn the_audit_has_no_name_nor_place() {
        let scene = Scene::new();
        scene.registered(&scene.owner).await;
        let recorded = scene.developments.events()[0].payload.to_string();
        for text in ["Inventado", "Exemplo", "Bueno"] {
            assert!(!recorded.contains(text), "{recorded}");
        }
    }
}
