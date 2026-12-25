use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use uuid::Uuid;

use super::changes::PropertyChanges;
use super::{PropertyDesk, PropertyDetails, WRITE};
use crate::application::audit;
use crate::application::repositories::traits::PropertyChange;
use crate::enterprise::entities::RENTAL_IN_FORCE;
use crate::enterprise::value_objects::{HistoryKind, Status};

pub struct UpdatePropertyRequest {
    pub id: Uuid,
    pub version: i64,
    pub accepts_loss: bool,
    pub changes: PropertyChanges,
}

pub struct UpdatePropertyResponse {
    pub data: PropertyDetails,
}

pub struct UpdatePropertyUseCase {
    desk: PropertyDesk,
}

impl UpdatePropertyUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePropertyRequest,
    ) -> Result<UpdatePropertyResponse, UseCaseError> {
        actor.require(WRITE)?;

        let before = self.desk.find_to_write(actor, request.id).await?.property;
        let data = request.changes.apply(before.data().clone());
        let loses_rent = before.record().status == Status::Rented && !data.purpose.has_rent();
        let repository = &self.desk.property_repository;
        let workspace_id = actor.workspace_id();
        // Otherwise the answer sends the person to the status, which the rental does not let change.
        if loses_rent
            && repository
                .has_rental_in_force(workspace_id, request.id)
                .await?
        {
            return Err(UseCaseError::Refused(RENTAL_IN_FORCE.into()));
        }
        let today = clock::business_date(clock::now());
        let after = before.changed(request.version, data, request.accepts_loss, today)?;
        if after.data() != before.data() {
            let changes = audit::data_changes(before.data(), after.data());
            let audit = audit::property_event(actor, AuditAction::Updated, &after, changes)?;
            let change = PropertyChange {
                kind: HistoryKind::Updated,
                member_id: self.desk.member_id(actor).await?,
                before,
                after,
                audit,
            };
            repository.save(actor, change).await?;
        }
        let data = self.desk.details(actor, request.id).await?;
        Ok(UpdatePropertyResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;
    use crate::application::repositories::traits::HistoryEvent;
    use crate::enterprise::value_objects::Section;

    fn price(cents: i64) -> PropertyChanges {
        PropertyChanges {
            sale_price_cents: Some(Some(cents)),
            ..PropertyChanges::default()
        }
    }

    #[tokio::test]
    async fn a_price_informed_and_changed_twice_leaves_three_lines_and_the_same_one_leaves_none() {
        let scene = Scene::new();
        let created = scene.register(&scene.owner, price(100)).await.unwrap();
        let id = created.stored.property.record().id;
        assert!(!created.stored.has_price_history);
        scene
            .update(&scene.broker, id, 1, price(200))
            .await
            .unwrap();
        let changed = scene.update(&scene.owner, id, 2, price(300)).await.unwrap();
        assert!(changed.stored.has_price_history);
        let same = scene.update(&scene.owner, id, 3, price(300)).await.unwrap();
        assert_eq!(same.stored.property.record().version, 3);

        let lines = scene.price_changes(id).await;
        let shown: Vec<_> = lines
            .iter()
            .map(|(line, name)| (line.price.from_cents, line.price.to_cents, name.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                (Some(200), Some(300), Some("Titular")),
                (Some(100), Some(200), Some("Corretora")),
                (None, Some(100), Some("Titular"))
            ]
        );
    }

    #[tokio::test]
    async fn an_old_version_another_account_and_no_permission_change_nothing() {
        let scene = Scene::new();
        let id = scene.registered().await;
        scene.update(&scene.owner, id, 1, price(100)).await.unwrap();
        for (actor, expected) in [
            (&scene.owner, 409),
            (&scene.stranger, 404),
            (&scene.finance, 403),
        ] {
            let refused = scene.update(actor, id, 1, price(200)).await;
            assert_eq!(status(refused), expected);
        }
        let kept = scene.get(&scene.owner, id).await.unwrap().stored.property;
        assert_eq!(kept.data().sale_price_cents, Some(100));
    }

    #[tokio::test]
    async fn an_omitted_field_stays_null_clears_it_and_the_history_has_no_values() {
        let scene = Scene::new();
        let id = scene.registered().await;
        let text = |value: &str| Some(Some(value.to_string()));
        let changes = PropertyChanges {
            street: text("Rua Inventada"),
            description: text("Texto"),
            ..PropertyChanges::default()
        };
        scene.update(&scene.owner, id, 1, changes).await.unwrap();
        let changes = PropertyChanges {
            description: Some(None),
            ..PropertyChanges::default()
        };
        let changed = scene.update(&scene.owner, id, 2, changes).await.unwrap();
        let data = changed.stored.property.data().clone();
        assert_eq!(data.street.as_deref(), Some("Rua Inventada"));
        assert_eq!(data.description, None);
        let events = scene.history(id).await;
        assert_eq!(
            events,
            [
                HistoryEvent::Updated(vec![Section::Description]),
                HistoryEvent::Updated(vec![Section::Location, Section::Description]),
                HistoryEvent::Registered,
            ]
        );
    }
}
