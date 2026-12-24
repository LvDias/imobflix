use std::sync::Arc;

use shared_kernel::UseCaseError;

use crate::application::ports::{PhotoSpace, SpaceAlert, SpaceWarning};
use crate::application::repositories::traits::PhotoRepository;

pub struct WatchPhotoSpaceUseCase {
    photo_repository: Arc<dyn PhotoRepository>,
    space: PhotoSpace,
    alert: Arc<dyn SpaceAlert>,
}

impl WatchPhotoSpaceUseCase {
    pub fn new(
        photo_repository: Arc<dyn PhotoRepository>,
        space: PhotoSpace,
        alert: Arc<dyn SpaceAlert>,
    ) -> Self {
        Self {
            photo_repository,
            space,
            alert,
        }
    }

    pub async fn handle(&self) -> Result<(), UseCaseError> {
        let warning = SpaceWarning {
            used_bytes: self.photo_repository.used_bytes().await?,
            total_bytes: self.space.total_bytes,
            disk: self.space.disk.space()?,
        };
        let is_filling_up = warning.used_bytes >= warning.total_bytes / 5 * 4;
        if is_filling_up || !warning.disk.has_room_for(0) {
            self.alert.send(warning).await?;
        }
        Ok(())
    }
}
