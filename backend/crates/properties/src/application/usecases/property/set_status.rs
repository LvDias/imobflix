use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, PropertyDetails, WRITE};
use crate::application::audit;
use crate::application::repositories::traits::PropertyChange;
use crate::enterprise::value_objects::{HistoryKind, Status};

pub struct SetPropertyStatusRequest {
    pub id: Uuid,
    pub version: i64,
    pub status: Status,
}

pub struct SetPropertyStatusResponse {
    pub data: PropertyDetails,
}

pub struct SetPropertyStatusUseCase {
    desk: PropertyDesk,
}

impl SetPropertyStatusUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetPropertyStatusRequest,
    ) -> Result<SetPropertyStatusResponse, UseCaseError> {
        actor.require(WRITE)?;

        let before = self.desk.find_to_write(actor, request.id).await?.property;
        let after = before.with_status(request.version, request.status)?;
        let [from, to] = [&before, &after].map(|property| property.record().status);
        if from != to {
            let changes = AuditChanges::new().value("status", vec![from.as_str(), to.as_str()]);
            let audit = audit::property_event(actor, AuditAction::Updated, &after, changes)?;
            let change = PropertyChange {
                kind: HistoryKind::StatusChanged,
                member_id: self.desk.member_id(actor).await?,
                before,
                after,
                audit,
            };
            self.desk.property_repository.save(actor, change).await?;
        }
        let data = self.desk.details(actor, request.id).await?;
        Ok(SetPropertyStatusResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;
    use crate::application::repositories::traits::HistoryEvent;

    #[tokio::test]
    async fn the_status_is_changed_by_hand_and_kept_in_the_history() {
        let scene = Scene::new();
        let id = scene.registered().await;
        for (actor, version, to, expected) in [
            (&scene.owner, 1, Status::Rented, 422),
            (&scene.owner, 9, Status::Sold, 409),
            (&scene.finance, 1, Status::Sold, 403),
            (&scene.stranger, 1, Status::Sold, 404),
        ] {
            let refused = scene.set_status(actor, id, version, to).await;
            assert_eq!(status(refused), expected);
        }
        for version in [1, 2] {
            let sold = scene.set_status(&scene.broker, id, version, Status::Sold);
            let sold = sold.await.unwrap().stored.property;
            assert_eq!(
                (sold.record().status, sold.record().version),
                (Status::Sold, 2)
            );
        }
        let change = HistoryEvent::StatusChanged {
            from: Some(Status::Available),
            to: Some(Status::Sold),
        };
        assert_eq!(scene.history(id).await, [change, HistoryEvent::Registered]);
    }
}
