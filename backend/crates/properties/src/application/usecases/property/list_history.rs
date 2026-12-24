use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, READ};
use crate::application::repositories::traits::HistoryLine;

pub struct ListPropertyHistoryRequest {
    pub id: Uuid,
    pub page: PageRequest,
}

pub struct ListPropertyHistoryResponse {
    pub data: Vec<(HistoryLine, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListPropertyHistoryUseCase {
    desk: PropertyDesk,
}

impl ListPropertyHistoryUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertyHistoryRequest,
    ) -> Result<ListPropertyHistoryResponse, UseCaseError> {
        actor.require(READ)?;

        self.desk.find(actor, request.id).await?;
        let workspace_id = actor.workspace_id();
        let (lines, total) = self
            .desk
            .property_repository
            .list_history(workspace_id, request.id, request.page)
            .await?;
        let names = self.desk.names(workspace_id).await?;
        let named = |line: HistoryLine| {
            let author = line.changed_by_member_id;
            let name = author.and_then(|id| names.get(&id).cloned());
            (line, name)
        };
        Ok(ListPropertyHistoryResponse {
            data: lines.into_iter().map(named).collect(),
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
        let id = scene.registered().await;
        let request = || ListPropertyHistoryRequest {
            id,
            page: PageRequest::default(),
        };
        let use_case = ListPropertyHistoryUseCase::new(scene.desk());
        let named = use_case.handle(&scene.broker, request()).await.unwrap();
        assert_eq!(named.data[0].1.as_deref(), Some("Titular"));
        scene.leaves(&scene.owner).await;
        let unnamed = use_case.handle(&scene.broker, request()).await.unwrap();
        assert_eq!((unnamed.data[0].1.clone(), unnamed.meta.total), (None, 1));
        for (actor, expected) in [(&scene.stranger, 404), (&scene.finance, 403)] {
            assert_eq!(status(use_case.handle(actor, request()).await), expected);
        }
    }
}
