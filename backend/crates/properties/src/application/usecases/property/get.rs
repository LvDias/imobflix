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

        let mut data = self.desk.details(actor, request.id).await?;
        let repeated = self.desk.repeated(actor, &[request.id]).await?;
        data.repeated = repeated.map(|mut found| found.remove(&request.id).unwrap_or_default());
        Ok(GetPropertyResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::changes::PropertyChanges;
    use super::super::list::{ListPropertiesRequest, ListPropertiesUseCase, tests::filter};
    use super::super::scene::{Scene, status};
    use super::super::{MANAGE, READ_DOCUMENTS, WRITE};
    use super::*;
    use crate::application::repositories::traits::PropertyFilter;
    use crate::enterprise::value_objects::BelongsTo;
    use shared_kernel::PageRequest;

    /// The one of Caio is of himself, so Bia sees nothing of it.
    #[tokio::test]
    async fn only_who_manages_the_agency_is_told_of_a_repeated_one_and_never_when_it_is_saved() {
        let scene = Scene::new();
        let broker = [READ, WRITE, READ_DOCUMENTS];
        let bia = scene.in_agency("Bia Inventada", &broker).await;
        let caio = scene.in_agency("Caio Inventado", &broker).await;
        let manager = [READ, WRITE, MANAGE, READ_DOCUMENTS];
        let owner = scene.in_agency("Titular", &manager).await;
        let changes = |number: &str| PropertyChanges {
            zip_code: Some(Some("74000-000".into())),
            number: Some(Some(number.into())),
            ..PropertyChanges::default()
        };
        let register = async |who, side, number| {
            let created = scene.register_with(who, Some(side), changes(number)).await;
            let created = created.unwrap();
            assert_eq!(created.repeated, None);
            created.stored.property.record().id
        };
        let hidden = register(&caio, BelongsTo::Captor, "10").await;
        let repeated = register(&bia, BelongsTo::Agency, "10").await;
        let alone = register(&bia, BelongsTo::Agency, "11").await;
        for reader in [&bia, &caio] {
            for id in [hidden, repeated, alone] {
                if let Ok(details) = scene.get(reader, id).await {
                    assert_eq!(details.repeated, None);
                }
            }
        }
        for (id, other) in [
            (hidden, Some(repeated)),
            (repeated, Some(hidden)),
            (alone, None),
        ] {
            let details = scene.get(&owner, id).await.unwrap();
            let others = details.repeated.unwrap();
            let others: Vec<_> = others.iter().map(|one| one.id).collect();
            assert_eq!(others, Vec::from_iter(other));
        }
        let saved = scene.update(&owner, repeated, 1, changes("10")).await;
        assert_eq!(saved.unwrap().repeated, None);

        let use_case = ListPropertiesUseCase::new(scene.desk());
        let marks = async |who, may_be_repeated| {
            let request = ListPropertiesRequest {
                page: PageRequest::default(),
                filter: PropertyFilter {
                    may_be_repeated,
                    ..filter()
                },
                side: None,
            };
            let listed = use_case.handle(who, request).await.unwrap();
            assert_eq!(listed.data.len() as u64, listed.meta.total);
            let marks = listed.data.iter().map(|line| line.may_be_repeated);
            let mut marks: Vec<_> = marks.collect();
            marks.sort_unstable();
            marks
        };
        assert_eq!(
            marks(&owner, false).await,
            [Some(false), Some(true), Some(true)]
        );
        assert_eq!(marks(&owner, true).await, [Some(true), Some(true)]);
        assert_eq!(marks(&bia, false).await, [None, None]);
        assert!(marks(&bia, true).await.is_empty());
        assert!(marks(&scene.owner, true).await.is_empty());
    }

    #[tokio::test]
    async fn an_individual_account_has_no_mark_of_a_repeated_one() {
        let scene = Scene::new();
        let mut ids = Vec::new();
        for _ in 0..2 {
            let changes = PropertyChanges {
                zip_code: Some(Some("74000-000".into())),
                number: Some(Some("10".into())),
                ..PropertyChanges::default()
            };
            let created = scene.register(&scene.owner, changes).await.unwrap();
            ids.push(created.stored.property.record().id);
        }
        for id in ids {
            assert_eq!(scene.get(&scene.owner, id).await.unwrap().repeated, None);
        }
        let use_case = ListPropertiesUseCase::new(scene.desk());
        for (may_be_repeated, expected) in [(false, 2), (true, 0)] {
            let request = ListPropertiesRequest {
                page: PageRequest::default(),
                filter: PropertyFilter {
                    may_be_repeated,
                    ..filter()
                },
                side: None,
            };
            let listed = use_case.handle(&scene.owner, request).await.unwrap();
            assert_eq!(
                (listed.data.len(), listed.meta.total),
                (expected, expected as u64)
            );
            assert!(
                listed
                    .data
                    .iter()
                    .all(|line| line.may_be_repeated.is_none())
            );
        }
    }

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
