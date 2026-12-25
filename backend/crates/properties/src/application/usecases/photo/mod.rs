pub mod clean_up;
pub mod list;
pub mod list_covers;
pub mod prepare;
pub mod prepare_again;
pub mod remove;
pub mod reorder;
pub mod send;
pub mod set_caption;
pub mod watch_space;

use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{Actor, Storage, UseCaseError};
use uuid::Uuid;

use super::property::PropertyDesk;
use crate::application::repositories::traits::{PhotoAlbum, PhotoRepository};
use crate::enterprise::entities::Photo;
use crate::enterprise::value_objects::{PhotoStatus, PhotoVersion};

const ADDRESS_LASTS: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone)]
pub struct PhotoView {
    pub photo: Photo,
    pub is_cover: bool,
    pub addresses: Vec<(PhotoVersion, String)>,
}

pub struct AlbumView {
    pub version: i64,
    pub photos: Vec<PhotoView>,
}

#[derive(Clone)]
pub struct PhotoDesk {
    pub property_desk: PropertyDesk,
    pub photo_repository: Arc<dyn PhotoRepository>,
    pub storage: Arc<dyn Storage>,
}

impl PhotoDesk {
    async fn album(&self, actor: &Actor, property_id: Uuid) -> Result<AlbumView, UseCaseError> {
        let album = self
            .photo_repository
            .album(actor.workspace_id(), property_id);
        let PhotoAlbum { version, photos } = album.await?;
        let is_ready = |photo: &Photo| photo.record().status == PhotoStatus::Ready;
        let cover = photos.iter().find(|photo| is_ready(photo));
        let cover = cover.map(|photo| photo.record().id);
        let mut shown = Vec::with_capacity(photos.len());
        for photo in photos {
            shown.push(PhotoView {
                is_cover: Some(photo.record().id) == cover,
                addresses: addresses(self.storage.as_ref(), &photo).await?,
                photo,
            });
        }
        Ok(AlbumView {
            version,
            photos: shown,
        })
    }

    async fn photo(
        &self,
        actor: &Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<PhotoView, UseCaseError> {
        let album = self.album(actor, property_id).await?;
        let mut photos = album.photos.into_iter();
        photos
            .find(|shown| shown.photo.record().id == id)
            .ok_or(UseCaseError::NotFound("photo"))
    }
}

async fn addresses(
    storage: &dyn Storage,
    photo: &Photo,
) -> Result<Vec<(PhotoVersion, String)>, UseCaseError> {
    let mut addresses = Vec::new();
    for version in &photo.record().versions {
        let key = photo.version_key(*version);
        let workspace_id = photo.record().workspace_id;
        let address = storage.presigned_get(workspace_id, &key, ADDRESS_LASTS);
        addresses.push((*version, address.await?));
    }
    Ok(addresses)
}

/// What stays behind when it fails is left to the cleanup.
async fn erase_files(storage: &dyn Storage, photo: &Photo) {
    let workspace_id = photo.record().workspace_id;
    let erased = async {
        for key in storage.list(workspace_id, &photo.folder()).await? {
            storage.delete(workspace_id, &key).await?;
        }
        Ok::<(), UseCaseError>(())
    };
    if let Err(error) = erased.await {
        tracing::error!(%workspace_id, %error, "the files of a photo were not erased, the cleanup will");
    }
}
