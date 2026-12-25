use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{OwnerDesk, READ_CUSTOMERS};
use crate::application::scope::{Access, Scope};
use crate::application::usecases::property::{ListedProperty, READ};

pub struct ListPropertiesOfOwnerRequest {
    pub contact_id: Uuid,
    pub page: PageRequest,
}

pub struct ListPropertiesOfOwnerResponse {
    pub data: Vec<ListedProperty>,
    pub meta: PageMeta,
}

pub struct ListPropertiesOfOwnerUseCase {
    desk: OwnerDesk,
}

impl ListPropertiesOfOwnerUseCase {
    pub fn new(desk: OwnerDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertiesOfOwnerRequest,
    ) -> Result<ListPropertiesOfOwnerResponse, UseCaseError> {
        actor.require(READ)?;
        actor.require(READ_CUSTOMERS)?;

        let contact_id = request.contact_id;
        let found = self.desk.owner_directory.list(actor, &[contact_id]).await?;
        if !found.iter().any(|contact| !contact.is_removed) {
            return Err(UseCaseError::NotFound("contact"));
        }
        let (data, total) = self
            .desk
            .owner_repository
            .list_properties(
                Scope::from(actor).seen(Access::Everything),
                contact_id,
                request.page,
            )
            .await?;
        Ok(ListPropertiesOfOwnerResponse {
            data: self.desk.property_desk.listed(actor, data).await?,
            meta: request.page.meta(total),
        })
    }
}
