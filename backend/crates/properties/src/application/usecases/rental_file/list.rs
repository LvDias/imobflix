use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::RentalFileDesk;
use crate::application::scope::Scope;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::entities::RentalFile;

pub struct ListRentalFilesRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
}

pub struct ListRentalFilesResponse {
    /// Without a name when the person left the account.
    pub data: Vec<(RentalFile, Option<String>)>,
    pub can_send: bool,
    pub can_remove: bool,
}

pub struct ListRentalFilesUseCase {
    desk: RentalFileDesk,
}

impl ListRentalFilesUseCase {
    pub fn new(desk: RentalFileDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRentalFilesRequest,
    ) -> Result<ListRentalFilesResponse, UseCaseError> {
        require_documents(actor)?;

        let workspace_id = actor.workspace_id();
        let (property_id, rental_id) = (request.property_id, request.rental_id);
        let property = self.desk.property_desk.find(actor, property_id).await?;
        let rental = self.desk.rental(actor, property_id, rental_id).await?;
        let repository = &self.desk.rental_file_repository;
        let files = repository.list(workspace_id, rental_id).await?;
        let names = self.desk.property_desk.names(workspace_id).await?;
        let named = |file: RentalFile| {
            let name = names.get(&file.record().sent_by_member_id).cloned();
            (file, name)
        };
        let can_remove = Scope::from(actor).has_open_writes() && actor.require(WRITE).is_ok();
        Ok(ListRentalFilesResponse {
            data: files.into_iter().map(named).collect(),
            can_send: can_remove
                && property.property.record().anonymized_at.is_none()
                && rental.record().anonymized_parties == 0,
            can_remove,
        })
    }
}
