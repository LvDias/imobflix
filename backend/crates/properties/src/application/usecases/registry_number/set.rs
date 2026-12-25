use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{MaskedRegistryNumber, RegistryNumberDesk, require_documents};
use crate::application::audit;
use crate::application::repositories::traits::RegistryNumberUpdate;
use crate::application::usecases::property::WRITE;
use crate::enterprise::value_objects::RegistryNumber;

pub struct SetRegistryNumberRequest {
    pub id: Uuid,
    pub version: i64,
    pub registry_number: Option<String>,
}

pub struct SetRegistryNumberResponse {
    pub data: MaskedRegistryNumber,
}

pub struct SetRegistryNumberUseCase {
    desk: RegistryNumberDesk,
}

impl SetRegistryNumberUseCase {
    pub fn new(desk: RegistryNumberDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetRegistryNumberRequest,
    ) -> Result<SetRegistryNumberResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let desk = &self.desk.property_desk;
        let before = desk.find_to_write(actor, request.id).await?.property;
        let after = before.touched(request.version)?;
        let registry_number = RegistryNumber::parse(request.registry_number)?;
        let repository = &self.desk.registry_number_repository;
        if repository.find(actor.workspace_id(), request.id).await? != registry_number {
            let changes = AuditChanges::new().changed("registry_number");
            let audit = audit::property_event(actor, AuditAction::Updated, &after, changes)?;
            let update = RegistryNumberUpdate {
                member_id: desk.member_id(actor).await?,
                before,
                after,
                registry_number,
                audit,
            };
            repository.save(actor, update).await?;
        }
        let data = self.desk.masked(actor, request.id).await?;
        Ok(SetRegistryNumberResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::RegistryNumberDesk;
    use super::super::get::{GetRegistryNumberRequest, GetRegistryNumberUseCase};
    use super::super::list_matches::{
        ListRegistryNumberMatchesRequest, ListRegistryNumberMatchesUseCase,
    };
    use super::super::reveal::{RevealRegistryNumberRequest, RevealRegistryNumberUseCase};
    use super::*;
    use crate::application::ports::fakes::InMemoryRevealLimit;
    use crate::application::repositories::traits::HistoryEvent;
    use crate::application::usecases::property::scene::{Scene, status};
    use crate::application::usecases::property::{READ, READ_DOCUMENTS};
    use crate::enterprise::value_objects::Section;

    fn desk(scene: &Scene) -> RegistryNumberDesk {
        RegistryNumberDesk {
            property_desk: scene.desk(),
            registry_number_repository: scene.properties.clone(),
        }
    }

    async fn set(
        scene: &Scene,
        actor: &Actor,
        (id, version): (Uuid, i64),
        number: Option<&str>,
    ) -> Result<MaskedRegistryNumber, UseCaseError> {
        let request = SetRegistryNumberRequest {
            id,
            version,
            registry_number: number.map(Into::into),
        };
        let use_case = SetRegistryNumberUseCase::new(desk(scene));
        Ok(use_case.handle(actor, request).await?.data)
    }

    async fn get(
        scene: &Scene,
        actor: &Actor,
        id: Uuid,
    ) -> Result<MaskedRegistryNumber, UseCaseError> {
        let use_case = GetRegistryNumberUseCase::new(desk(scene));
        let request = GetRegistryNumberRequest { id };
        Ok(use_case.handle(actor, request).await?.data)
    }

    async fn reveal(scene: &Scene, actor: &Actor, id: Uuid) -> Result<String, UseCaseError> {
        let limit = Arc::new(InMemoryRevealLimit::default());
        let use_case = RevealRegistryNumberUseCase::new(desk(scene), limit);
        let request = RevealRegistryNumberRequest { id };
        Ok(use_case.handle(actor, request).await?.data)
    }

    async fn matches(
        scene: &Scene,
        actor: &Actor,
        except_id: Option<Uuid>,
    ) -> Result<usize, UseCaseError> {
        let request = ListRegistryNumberMatchesRequest {
            registry_number: Some("12345".into()),
            except_id,
        };
        let use_case = ListRegistryNumberMatchesUseCase::new(desk(scene));
        Ok(use_case.handle(actor, request).await?.data.len())
    }

    #[tokio::test]
    async fn the_number_is_masked_until_revealed_and_never_reaches_the_audit() {
        let scene = Scene::new();
        let id = scene.registered().await;
        let broker = scene.member("Corretor", &[READ, WRITE, READ_DOCUMENTS]);
        let saved = set(&scene, &broker, (id, 1), Some("12.345")).await.unwrap();
        assert_eq!(
            (saved.property_version, saved.masked.as_deref()),
            (2, Some("••.•45"))
        );
        assert_eq!(get(&scene, &broker, id).await.unwrap(), saved);
        let same = set(&scene, &broker, (id, 2), Some(" 12.345 "))
            .await
            .unwrap();
        assert_eq!(same.property_version, 2);
        assert_eq!(reveal(&scene, &broker, id).await.unwrap(), "12.345");
        assert_eq!(matches(&scene, &broker, None).await.unwrap(), 1);
        assert_eq!(matches(&scene, &broker, Some(id)).await.unwrap(), 0);
        let changed = HistoryEvent::Updated(vec![Section::RegistryNumber]);
        assert_eq!(scene.history(id).await[0], changed);
        let events = scene.properties.events();
        assert_eq!(events.len(), 3);
        // Whole, because a random id may have three digits of it.
        for event in &events {
            let payload = event.payload.to_string();
            assert!(!payload.contains("12.345") && !payload.contains("12345"));
        }

        let cleared = set(&scene, &broker, (id, 2), None).await.unwrap();
        assert_eq!((cleared.property_version, cleared.masked), (3, None));
        assert_eq!(status(reveal(&scene, &broker, id).await), 404);
    }

    #[tokio::test]
    async fn without_the_permission_of_documents_nobody_sees_it_nor_whether_it_repeats() {
        let scene = Scene::new();
        let id = scene.registered().await;
        let assistant = scene.member("Assistente", &[READ, WRITE, "customer:read"]);
        let reader = scene.member("Leitora", &[READ, READ_DOCUMENTS]);
        let broker = scene.member("Corretor", &[READ, WRITE, READ_DOCUMENTS]);
        set(&scene, &broker, (id, 1), Some("12.345")).await.unwrap();
        assert_eq!(status(get(&scene, &assistant, id).await), 403);
        assert_eq!(status(reveal(&scene, &assistant, id).await), 403);
        assert_eq!(status(matches(&scene, &assistant, None).await), 403);
        assert_eq!(status(set(&scene, &assistant, (id, 2), None).await), 403);
        assert_eq!(status(set(&scene, &reader, (id, 2), None).await), 403);
        assert_eq!(status(set(&scene, &broker, (id, 1), None).await), 409);
        assert_eq!(
            status(set(&scene, &broker, (id, 2), Some("abc")).await),
            422
        );
    }
}
