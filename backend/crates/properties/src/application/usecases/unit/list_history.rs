use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::UnitDesk;
use crate::application::repositories::traits::UnitEvent;
use crate::application::usecases::property::READ;

pub struct ListUnitHistoryRequest {
    /// Of the development and of the unit.
    pub ids: (Uuid, Uuid),
    pub page: PageRequest,
}

pub struct ListUnitHistoryResponse {
    /// With the name of who is still in the account.
    pub data: Vec<(UnitEvent, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListUnitHistoryUseCase {
    desk: UnitDesk,
}

impl ListUnitHistoryUseCase {
    pub fn new(desk: UnitDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListUnitHistoryRequest,
    ) -> Result<ListUnitHistoryResponse, UseCaseError> {
        actor.require(READ)?;

        self.desk.find(actor, request.ids).await?;
        let workspace_id = actor.workspace_id();
        let repository = &self.desk.unit_repository;
        let events = repository.list_history(workspace_id, request.ids, request.page);
        let (events, total) = events.await?;
        let names = self
            .desk
            .development_desk
            .property_desk
            .names(workspace_id)
            .await?;
        let named = events.into_iter().map(|event| {
            let name = names.get(&event.changed_by_member_id).cloned();
            (event, name)
        });
        Ok(ListUnitHistoryResponse {
            data: named.collect(),
            meta: request.page.meta(total),
        })
    }
}
