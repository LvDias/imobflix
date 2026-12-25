use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{DevelopmentDesk, WRITE};
use crate::application::audit::developer_renamed;
use crate::enterprise::entities::Developer;

pub struct RenameDeveloperRequest {
    pub id: Uuid,
    pub version: i64,
    pub name: String,
}

pub struct RenameDeveloperResponse {
    pub data: Developer,
}

pub struct RenameDeveloperUseCase {
    desk: DevelopmentDesk,
}

impl RenameDeveloperUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RenameDeveloperRequest,
    ) -> Result<RenameDeveloperResponse, UseCaseError> {
        actor.require(WRITE)?;

        let repository = &self.desk.development_repository;
        let before = repository
            .find_developer(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("developer"))?;
        let renamed = before.renamed(request.version, request.name)?;
        if renamed.name == before.name {
            return Ok(RenameDeveloperResponse { data: before });
        }
        let audit = developer_renamed(actor, &renamed)?;
        repository.rename_developer(&renamed, audit).await?;
        Ok(RenameDeveloperResponse { data: renamed })
    }
}

#[cfg(test)]
mod tests {
    use super::super::changes::DevelopmentChanges;
    use super::super::scene::{Scene, saved, status};
    use super::*;

    #[tokio::test]
    async fn the_new_name_is_in_every_development_and_never_joins_two_developers() {
        let scene = Scene::new();
        let first = scene.registered(&scene.owner).await;
        let second = scene.registered(&scene.owner).await;
        let third = scene.registered(&scene.owner).await;
        let other = DevelopmentChanges {
            developer_name: Some("Outra Exemplo".into()),
            ..DevelopmentChanges::default()
        };
        saved(scene.update(&scene.owner, third, 1, other).await.unwrap());
        let developer = scene
            .get(&scene.owner, first)
            .await
            .unwrap()
            .stored
            .developer;
        assert_eq!(developer.developments_count, 2);

        let use_case = RenameDeveloperUseCase::new(scene.desk());
        let rename = |actor, version, name: &str| {
            let request = RenameDeveloperRequest {
                id: developer.id,
                version,
                name: name.into(),
            };
            use_case.handle(actor, request)
        };
        let renamed = rename(&scene.broker, 1, "Exemplo Construções").await;
        assert_eq!(renamed.unwrap().data.version, 2);
        for id in [first, second] {
            let found = scene.get(&scene.owner, id).await.unwrap().stored;
            assert_eq!(found.developer.name, "Exemplo Construções");
            assert_eq!(found.development.record().version, 1);
        }
        for (actor, version, name, expected) in [
            (&scene.owner, 1, "Atrasada", 409),
            (&scene.owner, 2, "OUTRA EXEMPLO", 409),
            (&scene.owner, 2, " ", 422),
            (&scene.stranger, 2, "Alheia", 404),
            (&scene.finance, 2, "Sem permissão", 403),
        ] {
            assert_eq!(status(rename(actor, version, name).await), expected);
        }
    }
}
