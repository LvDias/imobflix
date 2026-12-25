use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, READ};
use crate::application::scope::{Access, Scope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captor {
    pub member_id: Uuid,
    pub name: String,
}

pub struct ListCaptorsResponse {
    pub data: Vec<Captor>,
}

/// Only of the properties that the person sees: a colleague with none of these is not told about.
pub struct ListCaptorsUseCase {
    desk: PropertyDesk,
}

impl ListCaptorsUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListCaptorsResponse, UseCaseError> {
        actor.require(READ)?;

        let seen = Scope::from(actor).seen(Access::Overview);
        let captors = self.desk.property_repository.list_captors(seen).await?;
        let mut names = self.desk.names(actor.workspace_id()).await?;
        let named = |member_id| {
            let name = names.remove(&member_id)?;
            Some(Captor { member_id, name })
        };
        let mut data: Vec<_> = captors.into_iter().filter_map(named).collect();
        data.sort_by_cached_key(|captor| (captor.name.to_lowercase(), captor.member_id));
        Ok(ListCaptorsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::super::{MANAGE, READ_DOCUMENTS, WRITE};
    use super::*;
    use crate::enterprise::value_objects::BelongsTo;

    #[tokio::test]
    async fn each_one_reads_only_the_captors_of_what_they_see() {
        let scene = Scene::new();
        let broker = [READ, WRITE, READ_DOCUMENTS];
        let zeca = scene.in_agency("zeca Inventado", &broker).await;
        let bia = scene.in_agency("Bia Inventada", &broker).await;
        let caio = scene.in_agency("Caio Inventado", &broker).await;
        scene.in_agency("Sem Imóveis", &broker).await;
        let owner = scene
            .in_agency("Titular", &[READ, WRITE, MANAGE, READ_DOCUMENTS])
            .await;
        let assistant = scene.in_agency("Assistente", &[READ, WRITE]).await;
        for (captor, side) in [
            (&zeca, BelongsTo::Agency),
            (&zeca, BelongsTo::Agency),
            (&bia, BelongsTo::Agency),
            (&caio, BelongsTo::Captor),
        ] {
            scene.register_for(captor, Some(side)).await.unwrap();
        }
        let use_case = ListCaptorsUseCase::new(scene.desk());
        let every = [&bia, &caio, &zeca].map(|who| who.agency_member_id().unwrap());
        let of_the_agency = [every[0], every[2]];
        for (reader, expected) in [
            (&owner, &every[..]),
            (&caio, &every[..]),
            (&bia, &of_the_agency[..]),
            (&assistant, &of_the_agency[..]),
            (&scene.owner, &[][..]),
        ] {
            let listed = use_case.handle(reader).await.unwrap().data;
            let ids: Vec<_> = listed.iter().map(|captor| captor.member_id).collect();
            assert_eq!(ids, expected);
        }
        assert_eq!(status(use_case.handle(&scene.finance).await), 403);
    }
}
