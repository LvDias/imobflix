use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{OwnerDesk, PropertyOwners, READ_CUSTOMERS};
use crate::application::usecases::property::READ;

pub struct ListPropertyOwnersRequest {
    pub id: Uuid,
}

pub struct ListPropertyOwnersResponse {
    pub data: PropertyOwners,
}

pub struct ListPropertyOwnersUseCase {
    desk: OwnerDesk,
}

impl ListPropertyOwnersUseCase {
    pub fn new(desk: OwnerDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertyOwnersRequest,
    ) -> Result<ListPropertyOwnersResponse, UseCaseError> {
        actor.require(READ)?;
        actor.require(READ_CUSTOMERS)?;

        let data = self.desk.owners(actor, request.id).await?;
        Ok(ListPropertyOwnersResponse { data })
    }
}
