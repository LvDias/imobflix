use serde_json::json;
use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{MANAGE, PropertyDesk, PropertyDetails};
use crate::application::audit;
use crate::application::repositories::traits::PropertyChange;
use crate::application::scope::Scope;
use crate::enterprise::entities::Property;
use crate::enterprise::value_objects::HistoryKind;

pub struct ChangeCaptorRequest {
    pub id: Uuid,
    pub version: i64,
    pub member_id: Uuid,
}

pub struct ChangeCaptorResponse {
    pub data: PropertyDetails,
}

/// Who receives it reads the owner and the address from then on, and who had it stops.
pub struct ChangeCaptorUseCase {
    desk: PropertyDesk,
}

impl ChangeCaptorUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeCaptorRequest,
    ) -> Result<ChangeCaptorResponse, UseCaseError> {
        actor.require(MANAGE)?;

        let before = self.desk.find_to_write(actor, request.id).await?.property;
        let listing = before.record().listing.as_ref();
        if !listing.is_some_and(|listing| Scope::from(actor).can_change_captor(listing)) {
            return Err(UseCaseError::Forbidden);
        }
        let after = before.with_captor(request.version, request.member_id)?;
        let captor = |property: &Property| {
            let listing = property.record().listing.as_ref();
            listing.and_then(|listing| listing.captor_member_id)
        };
        let [from, to] = [captor(&before), captor(&after)];
        if from != to {
            let changes = AuditChanges::new().value("captor_member_id", json!([from, to]));
            let audit = audit::property_event(actor, AuditAction::Updated, &after, changes)?;
            let change = PropertyChange {
                kind: HistoryKind::Updated,
                member_id: self.desk.member_id(actor).await?,
                before,
                after,
                audit,
            };
            let repository = &self.desk.property_repository;
            repository
                .change_captor(actor, request.member_id, change)
                .await?;
        }
        let data = self.desk.details(actor, request.id).await?;
        Ok(ChangeCaptorResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::super::{READ, READ_DOCUMENTS, WRITE};
    use super::*;
    use crate::application::repositories::traits::HistoryEvent;
    use crate::enterprise::value_objects::{BelongsTo, Section};

    #[tokio::test]
    async fn only_who_manages_gives_a_property_of_the_agency_to_another_captor() {
        let scene = Scene::new();
        let whole = [READ, WRITE, MANAGE, READ_DOCUMENTS];
        let owner = scene.in_agency("Titular", &whole).await;
        let bia = scene.in_agency("Bia Inventada", &whole[..2]).await;
        let broker = [READ, WRITE, READ_DOCUMENTS];
        let caio = scene.in_agency("Caio Inventado", &broker).await;
        let caio_id = caio.agency_member_id().unwrap();
        let use_case = ChangeCaptorUseCase::new(scene.desk());
        let change = async |who: &Actor, id: Uuid, version: i64| {
            let request = ChangeCaptorRequest {
                id,
                version,
                member_id: caio_id,
            };
            Ok::<_, UseCaseError>(use_case.handle(who, request).await?.data)
        };
        let of = async |belongs_to| {
            let registered = scene.register_for(&owner, Some(belongs_to)).await;
            registered.unwrap().stored.property.record().id
        };
        let id = of(BelongsTo::Agency).await;
        for (who, version, expected) in [(&bia, 1, 403), (&caio, 1, 403), (&owner, 9, 409)] {
            assert_eq!(status(change(who, id, version).await), expected);
        }
        let own = of(BelongsTo::Captor).await;
        assert_eq!(status(change(&owner, own, 1).await), 403);
        assert_eq!(status(change(&owner, Uuid::now_v7(), 1).await), 404);
        // An individual account has no captor.
        let alone = scene.registered().await;
        assert_eq!(status(change(&scene.owner, alone, 1).await), 403);

        let recorded = scene.properties.events().len();
        // The second changes nothing.
        for version in [1, 2] {
            let saved = change(&owner, id, version).await.unwrap();
            assert_eq!(saved.stored.property.record().version, 2);
            let listing = saved.listing.unwrap();
            assert_eq!(listing.captor.as_deref(), Some("Caio Inventado"));
            assert!(!listing.is_captor && listing.can_change_captor);
        }
        let events = scene.properties.events();
        assert_eq!(events.len(), recorded + 1);
        let payload = events.last().unwrap().payload.to_string();
        for member in [owner.agency_member_id().unwrap(), caio_id] {
            assert!(payload.contains(&member.to_string()), "{payload}");
        }
        assert!(scene.get(&caio, id).await.is_ok());
        let history = scene.properties.history(owner.workspace_id(), id);
        let changed = HistoryEvent::Updated(vec![Section::Captor]);
        assert_eq!(history[0].event, changed);
    }
}
