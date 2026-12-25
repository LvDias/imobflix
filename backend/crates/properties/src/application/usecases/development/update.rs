use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::changes::DevelopmentChanges;
use super::{DevelopmentAttempt, DevelopmentDesk, WRITE};
use crate::application::audit::development_event;
use crate::application::repositories::traits::DevelopmentChange;
use crate::enterprise::entities::DevelopmentData;
use crate::enterprise::value_objects::DevelopmentEventKind;

pub struct UpdateDevelopmentRequest {
    pub id: Uuid,
    pub version: i64,
    pub changes: DevelopmentChanges,
    pub accepts_same_name: bool,
}

pub struct UpdateDevelopmentResponse {
    pub data: DevelopmentAttempt,
}

pub struct UpdateDevelopmentUseCase {
    desk: DevelopmentDesk,
}

impl UpdateDevelopmentUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDevelopmentRequest,
    ) -> Result<UpdateDevelopmentResponse, UseCaseError> {
        actor.require(WRITE)?;

        let repository = &self.desk.development_repository;
        let before = self.desk.find(actor, request.id).await?.development;
        let data = request.changes.apply(before.data().clone());
        let mut after = before.changed(request.version, data)?;
        let developer_name = &after.data().developer_name;
        if *developer_name != before.data().developer_name {
            let known = repository.find_developer_name(actor.workspace_id(), developer_name);
            if let Some(known) = known.await? {
                after = after.by_developer(known);
            }
        }
        if after.data() != before.data() {
            let named = |data: &DevelopmentData| {
                [&data.name, &data.state, &data.city].map(|text| text.to_string())
            };
            if !request.accepts_same_name
                && named(before.data()) != named(after.data())
                && let Some(same) = repository.find_same_name(&after).await?
            {
                let data = DevelopmentAttempt::SameName(same);
                return Ok(UpdateDevelopmentResponse { data });
            }
            let sections = before.data().changed_sections(after.data());
            let changes = sections
                .iter()
                .fold(AuditChanges::new(), |changes, section| {
                    changes.changed(section.as_str())
                });
            let change = DevelopmentChange {
                kind: DevelopmentEventKind::Updated,
                member_id: self.desk.property_desk.member_id(actor).await?,
                audit: development_event(actor, AuditAction::Updated, &after, changes)?,
                before,
                after,
            };
            repository.save(change).await?;
        }
        let details = self.desk.details(actor, request.id).await?;
        let data = DevelopmentAttempt::Saved(Box::new(details));
        Ok(UpdateDevelopmentResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, saved, status};
    use super::*;
    use crate::enterprise::value_objects::{DevelopmentSection, Works};
    use crate::test_support::tower;

    fn text(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    #[tokio::test]
    async fn what_was_left_out_stays_and_saving_the_same_changes_nothing() {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        let changes = || DevelopmentChanges {
            works: Some(Some(Works::Planned)),
            private_notes: Some(text("Nota")),
            ..DevelopmentChanges::default()
        };
        let after = scene.update(&scene.broker, id, 1, changes()).await.unwrap();
        let development = saved(after).stored.development;
        assert_eq!(development.data().name, "Residencial Inventado");
        assert_eq!(development.record().version, 2);
        let same = scene.update(&scene.owner, id, 2, changes()).await.unwrap();
        assert_eq!(saved(same).stored.development, development);

        let history = scene.history(id).await;
        assert_eq!(history.len(), 2);
        let sections = [DevelopmentSection::Data, DevelopmentSection::PrivateNotes];
        assert_eq!(history[0].sections, sections);
        for (actor, version, expected) in [
            (&scene.owner, 1, 409),
            (&scene.stranger, 2, 404),
            (&scene.finance, 2, 403),
        ] {
            let refused = scene.update(actor, id, version, changes()).await;
            assert_eq!(status(refused), expected);
        }
    }

    #[tokio::test]
    async fn another_developer_is_only_of_this_one_and_the_same_name_is_the_same_developer() {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        let by = |name: &str| DevelopmentChanges {
            developer_name: text(name),
            ..DevelopmentChanges::default()
        };
        let same = scene.update(&scene.owner, id, 1, by("CONSTRUTORA EXEMPLO"));
        let same = saved(same.await.unwrap()).stored;
        assert_eq!(same.developer.name, "Construtora Exemplo");
        assert_eq!(same.development.record().version, 1);

        let other = scene.update(&scene.owner, id, 1, by("Outra Exemplo"));
        let other = saved(other.await.unwrap()).stored;
        assert_ne!(other.developer.id, same.developer.id);
        assert_eq!(scene.developers(&scene.owner).await, ["Outra Exemplo"]);
    }

    #[tokio::test]
    async fn only_a_new_name_or_city_asks_about_the_other_one() {
        let scene = Scene::new();
        scene.registered(&scene.owner).await;
        let mut other = tower();
        other.name = "Outro".into();
        let sent = scene.register_as(&scene.owner, Uuid::now_v7(), other, false);
        let id = saved(sent.await.unwrap()).stored.development.record().id;
        let named = || DevelopmentChanges {
            name: text("residencial inventado"),
            ..DevelopmentChanges::default()
        };
        let asked = scene.update(&scene.owner, id, 1, named()).await.unwrap();
        assert!(matches!(asked, DevelopmentAttempt::SameName(_)));
        saved(scene.accept(&scene.owner, id, 1, named()).await.unwrap());
        let described = DevelopmentChanges {
            description: Some(text("Texto")),
            ..DevelopmentChanges::default()
        };
        saved(scene.update(&scene.owner, id, 2, described).await.unwrap());
    }
}
