use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{RegistryNumberDesk, require_documents};
use crate::application::repositories::traits::AddressMatch;
use crate::enterprise::value_objects::RegistryNumber;

pub struct ListRegistryNumberMatchesRequest {
    pub registry_number: Option<String>,
    pub except_id: Option<Uuid>,
}

pub struct ListRegistryNumberMatchesResponse {
    pub data: Vec<AddressMatch>,
}

pub struct ListRegistryNumberMatchesUseCase {
    desk: RegistryNumberDesk,
}

impl ListRegistryNumberMatchesUseCase {
    pub fn new(desk: RegistryNumberDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRegistryNumberMatchesRequest,
    ) -> Result<ListRegistryNumberMatchesResponse, UseCaseError> {
        require_documents(actor)?;

        let Some(number) = RegistryNumber::parse(request.registry_number)? else {
            return Ok(ListRegistryNumberMatchesResponse { data: Vec::new() });
        };
        let repository = &self.desk.registry_number_repository;
        let matches = repository.list_matches(actor.workspace_id(), &number, request.except_id);
        Ok(ListRegistryNumberMatchesResponse {
            data: matches.await?,
        })
    }
}
