use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{OwnerDesk, PropertyOwners, READ_CUSTOMERS};
use crate::application::audit;
use crate::application::people::PropertyPeople;
use crate::application::repositories::traits::OwnersUpdate;
use crate::application::scope::{Scope, Writer};
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::OwnersChange;

pub struct SetPropertyOwnersRequest {
    pub id: Uuid,
    pub version: i64,
    pub contact_ids: Vec<Uuid>,
}

pub struct SetPropertyOwnersResponse {
    pub data: PropertyOwners,
}

pub struct SetPropertyOwnersUseCase {
    desk: OwnerDesk,
}

impl SetPropertyOwnersUseCase {
    pub fn new(desk: OwnerDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetPropertyOwnersRequest,
    ) -> Result<SetPropertyOwnersResponse, UseCaseError> {
        actor.require(WRITE)?;
        actor.require(READ_CUSTOMERS)?;

        let desk = &self.desk.property_desk;
        let before = desk.find_to_write(actor, request.id).await?.property;
        if !Scope::from(actor).can_change_owners(before.record()) {
            return Err(UseCaseError::Forbidden);
        }
        let writer = Writer::of(actor, before.record());
        let after = before.touched(request.version)?;
        let (repository, directory) = (&*self.desk.owner_repository, &*self.desk.owner_directory);
        let owners = repository
            .list_ids(actor.workspace_id(), request.id)
            .await?;
        let people =
            PropertyPeople::read(actor, request.id, repository, directory, &owners).await?;
        let sent = people.ids("contact_ids", &request.contact_ids, &owners, false)?;
        let change = OwnersChange::between(&owners, &sent)?;
        if !change.is_empty() {
            let ids = |ids: &[Uuid]| ids.iter().map(Uuid::to_string).collect::<Vec<_>>();
            let changes = AuditChanges::new()
                .changed("owners")
                .value("added_contact_ids", ids(&change.added))
                .value("removed_contact_ids", ids(&change.removed));
            let audit = audit::property_event(actor, AuditAction::Updated, &after, changes)?;
            let update = OwnersUpdate {
                writer: &writer,
                member_id: desk.member_id(actor).await?,
                before,
                after,
                entering: people.entering(change.added.clone()),
                change,
                audit,
            };
            repository.save(update).await?;
        }
        let data = self.desk.owners(actor, request.id).await?;
        Ok(SetPropertyOwnersResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::list::{ListPropertyOwnersRequest, ListPropertyOwnersUseCase};
    use super::super::list_properties::{
        ListPropertiesOfOwnerRequest, ListPropertiesOfOwnerUseCase,
    };
    use super::*;
    use crate::application::repositories::traits::HistoryEvent;
    use crate::application::usecases::property::scene::{Scene, status};
    use crate::enterprise::value_objects::Section;
    use shared_kernel::PageRequest;

    async fn set(
        scene: &Scene,
        actor: &Actor,
        (id, version): (Uuid, i64),
        contact_ids: &[Uuid],
    ) -> Result<PropertyOwners, UseCaseError> {
        let request = SetPropertyOwnersRequest {
            id,
            version,
            contact_ids: contact_ids.to_vec(),
        };
        let use_case = SetPropertyOwnersUseCase::new(scene.owner_desk());
        Ok(use_case.handle(actor, request).await?.data)
    }

    async fn list(scene: &Scene, actor: &Actor, id: Uuid) -> Result<PropertyOwners, UseCaseError> {
        let use_case = ListPropertyOwnersUseCase::new(scene.owner_desk());
        let request = ListPropertyOwnersRequest { id };
        Ok(use_case.handle(actor, request).await?.data)
    }

    async fn owned(scene: &Scene, actor: &Actor, id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        let use_case = ListPropertiesOfOwnerUseCase::new(scene.owner_desk());
        let request = ListPropertiesOfOwnerRequest {
            contact_id: id,
            page: PageRequest::default(),
        };
        let found = use_case.handle(actor, request).await?.data;
        Ok(found
            .iter()
            .map(|one| one.stored.property.record().id)
            .collect())
    }

    #[tokio::test]
    async fn owners_come_in_and_go_with_only_their_ids_in_the_audit() {
        let scene = Scene::new();
        let id = scene.registered().await;
        let account = scene.owner.workspace_id();
        let [bruno, ana] =
            ["Bruno Inventado", "Ana Inventada"].map(|name| scene.owners.add(account, name));

        let set_ = set(&scene, &scene.broker, (id, 1), &[bruno, ana])
            .await
            .unwrap();
        let names: Vec<_> = set_
            .owners
            .iter()
            .map(|owner| owner.name.as_str())
            .collect();
        assert_eq!(
            (set_.property_version, names),
            (2, vec!["Ana Inventada", "Bruno Inventado"])
        );
        assert_eq!(list(&scene, &scene.broker, id).await.unwrap(), set_);
        assert_eq!(owned(&scene, &scene.broker, ana).await.unwrap(), [id]);
        let same = set(&scene, &scene.owner, (id, 2), &[ana, bruno])
            .await
            .unwrap();
        assert_eq!(same.property_version, 2);
        let left = set(&scene, &scene.owner, (id, 2), &[bruno]).await.unwrap();
        assert_eq!((left.property_version, left.owners.len()), (3, 1));
        assert!(owned(&scene, &scene.owner, ana).await.unwrap().is_empty());

        let changed = HistoryEvent::Updated(vec![Section::Owners]);
        assert_eq!(
            scene.history(id).await,
            [changed.clone(), changed, HistoryEvent::Registered]
        );
        let events = scene.properties.events();
        assert_eq!(events.len(), 3);
        let recorded = events[1].payload.to_string() + &events[2].payload.to_string();
        assert!(recorded.contains(&ana.to_string()));
        assert!(!recorded.contains("nventad") && !recorded.contains("62900000001"));
    }

    #[tokio::test]
    async fn nobody_else_reads_or_changes_the_owners() {
        let scene = Scene::new();
        let id = scene.registered().await;
        let ana = scene
            .owners
            .add(scene.owner.workspace_id(), "Ana Inventada");
        set(&scene, &scene.owner, (id, 1), &[ana]).await.unwrap();
        let reader = scene.member("Leitora", &["property:read", READ_CUSTOMERS]);
        let no_customers = scene.member("Sem clientes", &["property:read", WRITE]);
        for (actor, reads, writes) in [
            (&scene.stranger, 404, 404),
            (&scene.finance, 403, 403),
            (&no_customers, 403, 403),
        ] {
            assert_eq!(status(list(&scene, actor, id).await), reads);
            assert_eq!(status(owned(&scene, actor, ana).await), reads);
            assert_eq!(status(set(&scene, actor, (id, 2), &[]).await), writes);
        }
        assert_eq!(list(&scene, &reader, id).await.unwrap().owners.len(), 1);
        assert_eq!(status(set(&scene, &reader, (id, 2), &[]).await), 403);
        assert_eq!(status(set(&scene, &scene.owner, (id, 1), &[]).await), 409);
        scene.owners.remove(ana);
        assert_eq!(status(owned(&scene, &scene.owner, ana).await), 404);
        assert!(list(&scene, &scene.owner, id).await.unwrap().owners[0].is_removed);
    }
}
