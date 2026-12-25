use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{DevelopmentDesk, WRITE, can_manage};
use crate::application::audit::development_event;
use crate::application::repositories::traits::DevelopmentChange;
use crate::enterprise::value_objects::DevelopmentEventKind;

pub struct RemoveDevelopmentRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct RemoveDevelopmentUseCase {
    desk: DevelopmentDesk,
}

impl RemoveDevelopmentUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveDevelopmentRequest,
    ) -> Result<(), UseCaseError> {
        actor.require(WRITE)?;

        let before = self.desk.find(actor, request.id).await?.development;
        let member_id = self.desk.property_desk.member_id(actor).await?;
        if !can_manage(actor, member_id, &before) {
            return Err(UseCaseError::Forbidden);
        }
        let after = before.touched(request.version)?;
        let changes = AuditChanges::new();
        let change = DevelopmentChange {
            kind: DevelopmentEventKind::Removed,
            member_id,
            audit: development_event(actor, AuditAction::Deleted, &after, changes)?,
            before,
            after,
        };
        self.desk.development_repository.save(change).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};

    #[tokio::test]
    async fn only_who_registered_it_or_manages_the_account_removes_and_restores() {
        let scene = Scene::new();
        let of_owner = scene.registered(&scene.owner).await;
        for (actor, version, expected) in [
            (&scene.broker, 1, 403),
            (&scene.finance, 1, 403),
            (&scene.stranger, 1, 404),
            (&scene.owner, 2, 409),
        ] {
            let refused = scene.remove(actor, of_owner, version).await;
            assert_eq!(status(refused), expected);
        }
        scene.remove(&scene.owner, of_owner, 1).await.unwrap();
        assert_eq!(status(scene.get(&scene.owner, of_owner).await), 404);

        let of_broker = scene.registered(&scene.broker).await;
        scene.remove(&scene.broker, of_broker, 1).await.unwrap();
        assert_eq!(scene.removed(&scene.broker).await, [of_broker]);
        assert_eq!(scene.removed(&scene.owner).await, [of_broker, of_owner]);
        assert!(scene.developers(&scene.owner).await.is_empty());

        for actor in [&scene.broker, &scene.stranger] {
            assert_eq!(status(scene.restore(actor, of_owner).await), 404);
        }
        for id in [of_owner, of_broker] {
            let restored = scene.restore(&scene.owner, id).await.unwrap();
            assert_eq!(restored.stored.development.record().version, 3);
            assert_eq!(status(scene.restore(&scene.owner, id).await), 404);
        }
        assert!(scene.removed(&scene.owner).await.is_empty());
    }
}
