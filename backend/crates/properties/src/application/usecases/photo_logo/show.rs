use shared_kernel::{Actor, UseCaseError};

use super::{PhotoLogoDesk, PhotoLogoView};
use crate::application::usecases::property::READ;

pub struct ShowPhotoLogoResponse {
    pub data: PhotoLogoView,
}

pub struct ShowPhotoLogoUseCase {
    desk: PhotoLogoDesk,
}

impl ShowPhotoLogoUseCase {
    pub fn new(desk: PhotoLogoDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ShowPhotoLogoResponse, UseCaseError> {
        actor.require(READ)?;
        let data = self.desk.view(actor).await?;
        Ok(ShowPhotoLogoResponse { data })
    }
}
