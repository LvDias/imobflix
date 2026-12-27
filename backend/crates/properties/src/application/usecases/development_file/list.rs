use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::DevelopmentFileDesk;
use crate::application::usecases::property::READ;
use crate::enterprise::entities::DevelopmentFile;

pub struct ListDevelopmentFilesRequest {
    pub development_id: Uuid,
}

pub struct ListDevelopmentFilesResponse {
    pub data: Vec<DevelopmentFile>,
}

pub struct ListDevelopmentFilesUseCase {
    desk: DevelopmentFileDesk,
}

impl ListDevelopmentFilesUseCase {
    pub fn new(desk: DevelopmentFileDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDevelopmentFilesRequest,
    ) -> Result<ListDevelopmentFilesResponse, UseCaseError> {
        actor.require(READ)?;

        let repository = &self.desk.file_repository;
        let data = repository
            .list(actor.workspace_id(), request.development_id)
            .await?;
        Ok(ListDevelopmentFilesResponse { data })
    }
}
