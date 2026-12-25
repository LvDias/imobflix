use std::sync::Arc;

use shared_kernel::UseCaseError;

use crate::application::ports::{PhotoSpace, SpaceAlert, SpaceWarning};
use crate::application::repositories::traits::PhotoRepository;

pub struct WatchPhotoSpaceUseCase {
    photo_repository: Arc<dyn PhotoRepository>,
    space: PhotoSpace,
    alert: Arc<dyn SpaceAlert>,
}

/// Before the 20% that stop the files, so there is time to act.
const WARNING_PERCENT: u64 = 25;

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
        // One that fails does not hide the other.
        let disk = self.watch_disk().await;
        self.watch_photos().await?;
        disk
    }

    async fn watch_disk(&self) -> Result<(), UseCaseError> {
        let disk = self.space.disk.space()?;
        if !disk.keeps_free(WARNING_PERCENT, 0) {
            self.alert.send(SpaceWarning::Disk(disk)).await?;
        }
        Ok(())
    }

    async fn watch_photos(&self) -> Result<(), UseCaseError> {
        let used_bytes = self.photo_repository.used_bytes().await?;
        let total_bytes = self.space.total_bytes;
        if used_bytes >= total_bytes / 5 * 4 {
            let warning = SpaceWarning::Photos {
                used_bytes,
                total_bytes,
            };
            self.alert.send(warning).await?;
        }
        Ok(())
    }
}
