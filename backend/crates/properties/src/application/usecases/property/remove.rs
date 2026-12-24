use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, WRITE, can_manage};
use crate::application::audit;
use crate::application::repositories::traits::PropertyChange;
use crate::enterprise::value_objects::HistoryKind;

pub struct RemovePropertyRequest {
    pub id: Uuid,
    pub version: Option<i64>,
}

pub struct RemovePropertyResponse {
    pub data: Uuid,
}

pub struct RemovePropertyUseCase {
    desk: PropertyDesk,
}

impl RemovePropertyUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePropertyRequest,
    ) -> Result<RemovePropertyResponse, UseCaseError> {
        actor.require(WRITE)?;

        let version = request
            .version
            .ok_or_else(|| UseCaseError::validation("version", "Informe a versão do imóvel."))?;
        let before = self.desk.find(actor, request.id).await?.property;
        let member_id = self.desk.member_id(actor).await?;
        if !can_manage(actor, member_id, &before) {
            return Err(UseCaseError::Forbidden);
        }
        let after = before.touched(version)?;
        let changes = AuditChanges::new();
        let audit = audit::property_event(actor, AuditAction::Deleted, &after, changes)?;
        let change = PropertyChange {
            kind: HistoryKind::Removed,
            member_id,
            before,
            after,
            audit,
        };
        self.desk.property_repository.save(change).await?;
        Ok(RemovePropertyResponse { data: request.id })
    }
}

#[cfg(test)]
mod tests {
    use super::super::changes::PropertyChanges;
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn only_who_registered_it_or_manages_the_account_removes_and_restores() {
        let scene = Scene::new();
        let of_owner = scene.registered().await;
        assert_eq!(status(scene.remove(&scene.broker, of_owner, 1).await), 403);
        assert_eq!(
            status(scene.remove(&scene.stranger, of_owner, 1).await),
            404
        );
        assert_eq!(status(scene.remove(&scene.owner, of_owner, 2).await), 409);
        scene.remove(&scene.owner, of_owner, 1).await.unwrap();
        assert_eq!(status(scene.get(&scene.owner, of_owner).await), 404);
        assert_eq!(status(scene.remove(&scene.owner, of_owner, 2).await), 404);

        let of_broker = scene.register(&scene.broker, PropertyChanges::default());
        let of_broker = of_broker.await.unwrap().stored.property.record().id;
        scene.remove(&scene.broker, of_broker, 1).await.unwrap();
        assert_eq!(scene.removed(&scene.broker).await, [of_broker]);
        assert_eq!(scene.removed(&scene.owner).await, [of_broker, of_owner]);

        assert_eq!(status(scene.restore(&scene.broker, of_owner).await), 404);
        for id in [of_owner, of_broker] {
            let restored = scene.restore(&scene.owner, id).await.unwrap();
            assert_eq!(restored.stored.property.record().version, 3);
            assert_eq!(status(scene.restore(&scene.owner, id).await), 404);
        }
        assert!(scene.removed(&scene.owner).await.is_empty());
    }
}
