use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{AlbumView, PhotoDesk};
use crate::application::usecases::property::READ;

pub struct ListPhotosRequest {
    pub property_id: Uuid,
}

pub struct ListPhotosResponse {
    pub data: AlbumView,
}

pub struct ListPhotosUseCase {
    desk: PhotoDesk,
}

impl ListPhotosUseCase {
    pub fn new(desk: PhotoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPhotosRequest,
    ) -> Result<ListPhotosResponse, UseCaseError> {
        actor.require(READ)?;

        let data = self.desk.album(actor, request.property_id).await?;
        Ok(ListPhotosResponse { data })
    }
}
