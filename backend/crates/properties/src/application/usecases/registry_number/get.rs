use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{MaskedRegistryNumber, RegistryNumberDesk, require_documents};

pub struct GetRegistryNumberRequest {
    pub id: Uuid,
}

pub struct GetRegistryNumberResponse {
    pub data: MaskedRegistryNumber,
}

pub struct GetRegistryNumberUseCase {
    desk: RegistryNumberDesk,
}

impl GetRegistryNumberUseCase {
    pub fn new(desk: RegistryNumberDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetRegistryNumberRequest,
    ) -> Result<GetRegistryNumberResponse, UseCaseError> {
        require_documents(actor)?;

        let data = self.desk.masked(actor, request.id).await?;
        Ok(GetRegistryNumberResponse { data })
    }
}
