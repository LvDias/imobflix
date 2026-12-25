use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{RentalDesk, RentalView};
use crate::application::scope::Scope;
use crate::application::usecases::property::require_documents;

pub struct ListRentalsRequest {
    pub property_id: Uuid,
    pub page: PageRequest,
}

pub struct ListRentalsResponse {
    pub data: Vec<RentalView>,
    pub meta: PageMeta,
    pub can_register: bool,
}

pub struct ListRentalsUseCase {
    desk: RentalDesk,
}

impl ListRentalsUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRentalsRequest,
    ) -> Result<ListRentalsResponse, UseCaseError> {
        require_documents(actor)?;

        let (workspace_id, id) = (actor.workspace_id(), request.property_id);
        let property = self.desk.property_desk.find(actor, id).await?.property;
        let repository = &self.desk.rental_repository;
        let (rentals, total) = repository.list(workspace_id, id, request.page).await?;
        let is_open =
            property.record().anonymized_at.is_none() && property.data().purpose.has_rent();
        let can_register = is_open
            && Scope::from(actor).has_open_writes()
            && Scope::from(actor).can_edit(property.record())
            && repository.is_free(workspace_id, id).await?;
        Ok(ListRentalsResponse {
            data: self.desk.views(actor, &property, rentals).await?,
            meta: request.page.meta(total),
            can_register,
        })
    }
}
