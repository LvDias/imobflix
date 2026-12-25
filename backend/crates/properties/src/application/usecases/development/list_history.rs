use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::DevelopmentDesk;
use crate::application::repositories::traits::DevelopmentEvent;
use crate::application::usecases::property::READ;

pub struct ListDevelopmentHistoryRequest {
    pub id: Uuid,
    pub page: PageRequest,
}

pub struct ListDevelopmentHistoryResponse {
    pub data: Vec<(DevelopmentEvent, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListDevelopmentHistoryUseCase {
    desk: DevelopmentDesk,
}

impl ListDevelopmentHistoryUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDevelopmentHistoryRequest,
    ) -> Result<ListDevelopmentHistoryResponse, UseCaseError> {
        actor.require(READ)?;

        self.desk.find(actor, request.id).await?;
        let workspace_id = actor.workspace_id();
        let (events, total) = self
            .desk
            .development_repository
            .list_history(workspace_id, request.id, request.page)
            .await?;
        let names = self.desk.property_desk.names(workspace_id).await?;
        let named = |event: DevelopmentEvent| {
            let name = names.get(&event.changed_by_member_id).cloned();
            (event, name)
        };
        Ok(ListDevelopmentHistoryResponse {
            data: events.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn who_left_the_account_has_no_name_and_another_account_finds_nothing() {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        let request = || ListDevelopmentHistoryRequest {
            id,
            page: PageRequest::default(),
        };
        let use_case = ListDevelopmentHistoryUseCase::new(scene.desk());
        let named = use_case.handle(&scene.broker, request()).await.unwrap();
        assert_eq!(named.data[0].1.as_deref(), Some("Titular"));
        scene.people.leaves(&scene.owner).await;
        let unnamed = use_case.handle(&scene.broker, request()).await.unwrap();
        assert_eq!((unnamed.data[0].1.clone(), unnamed.meta.total), (None, 1));
        for (actor, expected) in [(&scene.stranger, 404), (&scene.finance, 403)] {
            assert_eq!(status(use_case.handle(actor, request()).await), expected);
        }
    }
}
