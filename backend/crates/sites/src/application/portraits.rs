use std::sync::Arc;

use shared_kernel::{OpenedFile, Storage, UseCaseError};
use time::Duration;
use tokio::sync::{Semaphore, SemaphorePermit};
use uuid::Uuid;

use super::door::no_site;
use super::ports::PortraitPreparer;
use crate::enterprise::entities::{Portrait, PortraitSize, Site};

/// The largest is for a large opening.
const WIDTHS: [u32; 3] = [160, 480, 960];
const CONTENT_TYPE: &str = "image/webp";
const IMAGES_AT_A_TIME: usize = 20;

/// Only some files are being opened at a time in each room, of all the sites together. The way to the visitor is
/// not counted here.
#[derive(Clone)]
pub struct ImageRoom(Arc<Semaphore>);

impl Default for ImageRoom {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(IMAGES_AT_A_TIME)))
    }
}

impl ImageRoom {
    pub fn enter(&self) -> Result<SemaphorePermit<'_>, UseCaseError> {
        self.0.try_acquire().map_err(|_| UseCaseError::Busy {
            retry_after: Duration::SECOND,
        })
    }
}

/// The copies of the photo of the broker that the site shows.
#[derive(Clone)]
pub struct PortraitFiles {
    storage: Arc<dyn Storage>,
    preparer: Arc<dyn PortraitPreparer>,
    room: ImageRoom,
}

impl PortraitFiles {
    pub fn new(
        storage: Arc<dyn Storage>,
        preparer: Arc<dyn PortraitPreparer>,
        room: ImageRoom,
    ) -> Self {
        Self {
            storage,
            preparer,
            room,
        }
    }

    pub async fn open(&self, site: &Site, width: u32) -> Result<OpenedFile, UseCaseError> {
        let portrait = site.portrait.as_ref();
        let file = portrait.and_then(|portrait| portrait.file(width));
        let file = file.ok_or_else(no_site)?;
        let _place = self.room.enter()?;
        let opened = self.storage.open(site.workspace_id, &file).await?;
        opened.ok_or_else(no_site)
    }

    pub async fn list(&self, workspace_id: Uuid) -> Result<Vec<String>, UseCaseError> {
        self.storage.list(workspace_id, Portrait::FOLDER).await
    }

    pub async fn make(
        &self,
        workspace_id: Uuid,
        source: String,
        photo: Vec<u8>,
    ) -> Result<Portrait, UseCaseError> {
        let mut portrait = Portrait {
            key: Uuid::new_v4(),
            source,
            sizes: Vec::new(),
        };
        for image in self.preparer.prepare(photo, &WIDTHS).await? {
            let size = PortraitSize {
                width: image.size.width,
                height: image.size.height,
            };
            // A small photo gives the same copy for more than one width.
            if portrait.file(size.width).is_some() {
                continue;
            }
            let file = Portrait::file_of(portrait.key, size.width);
            let stored = self
                .storage
                .put(workspace_id, &file, image.bytes, CONTENT_TYPE)
                .await;
            if let Err(error) = stored {
                self.forget(workspace_id, files_of(&portrait)).await;
                return Err(error);
            }
            portrait.sizes.push(size);
        }
        Ok(portrait)
    }

    /// Nobody reads them any more. One that stays is erased by the next change of the portrait.
    pub async fn forget(&self, workspace_id: Uuid, files: Vec<String>) {
        for file in files {
            if let Err(error) = self.storage.delete(workspace_id, &file).await {
                tracing::warn!(%error, "a portrait of a site was not erased");
            }
        }
    }
}

/// Every one of an account that is erased, also the ones that a failure left behind.
pub async fn erase_portraits(
    storage: &dyn Storage,
    workspace_id: Uuid,
) -> Result<(), UseCaseError> {
    for file in storage.list(workspace_id, Portrait::FOLDER).await? {
        storage.delete(workspace_id, &file).await?;
    }
    Ok(())
}

pub fn files_of(portrait: &Portrait) -> Vec<String> {
    let sizes = portrait.sizes.iter();
    sizes
        .map(|size| Portrait::file_of(portrait.key, size.width))
        .collect()
}
