use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::RentalDesk;
use crate::application::repositories::traits::RentedProperty;
use crate::application::scope::{Access, Scope};
use crate::application::usecases::property::require_documents;
use crate::enterprise::entities::Rental;

pub struct ListRentalsOfContactRequest {
    pub contact_id: Uuid,
    pub page: PageRequest,
}

pub struct ListRentalsOfContactResponse {
    pub data: Vec<(RentedProperty, Rental)>,
    pub today: Date,
    pub meta: PageMeta,
}

pub struct ListRentalsOfContactUseCase {
    desk: RentalDesk,
}

impl ListRentalsOfContactUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRentalsOfContactRequest,
    ) -> Result<ListRentalsOfContactResponse, UseCaseError> {
        require_documents(actor)?;

        let contact_id = request.contact_id;
        let found = self.desk.owner_directory.list(actor, &[contact_id]).await?;
        if !found.iter().any(|contact| !contact.is_removed) {
            return Err(UseCaseError::NotFound("contact"));
        }
        let (data, total) = self
            .desk
            .rental_repository
            .list_of_contact(
                Scope::from(actor).seen(Access::Everything),
                contact_id,
                request.page,
            )
            .await?;
        Ok(ListRentalsOfContactResponse {
            data,
            today: clock::business_date(clock::now()),
            meta: request.page.meta(total),
        })
    }
}
