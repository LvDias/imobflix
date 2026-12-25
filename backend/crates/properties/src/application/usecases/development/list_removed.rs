use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::{DevelopmentDesk, MANAGE, WRITE};
use crate::application::repositories::traits::RemovedDevelopment;

pub struct ListRemovedDevelopmentsRequest {
    pub page: PageRequest,
}

pub struct ListRemovedDevelopmentsResponse {
    pub data: Vec<(RemovedDevelopment, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListRemovedDevelopmentsUseCase {
    desk: DevelopmentDesk,
}

impl ListRemovedDevelopmentsUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRemovedDevelopmentsRequest,
    ) -> Result<ListRemovedDevelopmentsResponse, UseCaseError> {
        actor.require(WRITE)?;

        let workspace_id = actor.workspace_id();
        let only_registered_by = match actor.require(MANAGE) {
            Ok(()) => None,
            Err(_) => Some(self.desk.property_desk.member_id(actor).await?),
        };
        let (removed, total) = self
            .desk
            .development_repository
            .list_removed(workspace_id, only_registered_by, request.page)
            .await?;
        let names = self.desk.property_desk.names(workspace_id).await?;
        let named = |development: RemovedDevelopment| {
            let name = names.get(&development.removed_by_member_id).cloned();
            (development, name)
        };
        Ok(ListRemovedDevelopmentsResponse {
            data: removed.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}
