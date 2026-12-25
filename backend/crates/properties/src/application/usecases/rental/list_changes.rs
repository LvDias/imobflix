use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::RentalDesk;
use crate::application::repositories::traits::RentalChange;
use crate::application::usecases::property::require_documents;

pub struct ListRentalChangesRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub page: PageRequest,
}

pub struct ListRentalChangesResponse {
    /// Without a name when the person left the account.
    pub data: Vec<(RentalChange, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListRentalChangesUseCase {
    desk: RentalDesk,
}

impl ListRentalChangesUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRentalChangesRequest,
    ) -> Result<ListRentalChangesResponse, UseCaseError> {
        require_documents(actor)?;

        let workspace_id = actor.workspace_id();
        let (property_id, id) = (request.property_id, request.id);
        self.desk.property_desk.allow(actor, property_id).await?;
        let repository = &self.desk.rental_repository;
        let found = repository.find(workspace_id, property_id, id).await?;
        found.ok_or(UseCaseError::NotFound("property rental"))?;
        let (changes, total) = repository
            .list_changes(workspace_id, id, request.page)
            .await?;
        let names = self.desk.property_desk.names(workspace_id).await?;
        let named = |change: RentalChange| {
            let name = change.member_id.and_then(|id| names.get(&id).cloned());
            (change, name)
        };
        Ok(ListRentalChangesResponse {
            data: changes.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}
