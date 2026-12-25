use shared_kernel::{Actor, UseCaseError};

use super::{AlbumView, PhotoDesk};
use crate::application::usecases::property::READ;
use crate::enterprise::value_objects::PhotoOwner;

pub struct ListPhotosRequest {
    pub owner: PhotoOwner,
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

        let data = self.desk.album(actor, request.owner).await?;
        Ok(ListPhotosResponse { data })
    }
}
