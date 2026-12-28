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
use crate::application::ports::PhotoLimits;
use crate::application::repositories::traits::{
    PhotoAlbum, PhotoRepository, PhotosWaiting, WaitingReason,
};
use crate::application::scope::Writer;
use crate::enterprise::entities::Photo;
use crate::enterprise::value_objects::{PhotoOwner, PhotoStatus, PhotoVersion};

pub(super) const ADDRESS_LASTS: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone)]
pub struct PhotoView {
    pub photo: Photo,
    pub is_cover: bool,
    pub addresses: Vec<(PhotoVersion, String)>,
}

pub struct AlbumView {
    pub version: i64,
    pub photos: Vec<PhotoView>,
    pub waiting: Option<PhotosWaiting>,
}

#[derive(Clone)]
pub struct PhotoDesk {
    pub property_desk: PropertyDesk,
    pub photo_repository: Arc<dyn PhotoRepository>,
    pub storage: Arc<dyn Storage>,
    pub photo_limits: Arc<dyn PhotoLimits>,
    pub is_delivery_paused: bool,
}

impl PhotoDesk {
    /// The developments are only of an individual account, where everybody sees them.
    async fn allow(&self, actor: &Actor, owner: PhotoOwner) -> Result<(), UseCaseError> {
        match owner {
            PhotoOwner::Property(id) => self.property_desk.allow(actor, id).await,
            PhotoOwner::Development(_) | PhotoOwner::FloorPlan { .. } => Ok(()),
        }
    }

    async fn writer<'a>(
        &self,
        actor: &'a Actor,
        owner: PhotoOwner,
    ) -> Result<Writer<'a>, UseCaseError> {
        match owner {
            PhotoOwner::Property(id) => self.property_desk.writer(actor, id).await,
            PhotoOwner::Development(_) | PhotoOwner::FloorPlan { .. } => Ok(Writer {
                actor,
                listing: None,
            }),
        }
    }

    async fn album(&self, actor: &Actor, owner: PhotoOwner) -> Result<AlbumView, UseCaseError> {
        self.allow(actor, owner).await?;
        self.album_of(actor.workspace_id(), owner).await
    }

    async fn album_of(
        &self,
        workspace_id: Uuid,
        owner: PhotoOwner,
    ) -> Result<AlbumView, UseCaseError> {
        let album = self.photo_repository.album(workspace_id, owner);
        let PhotoAlbum {
            version,
            photos,
            mut waiting,
        } = album.await?;
        if let Some(waiting) = &mut waiting
            && waiting.reason == WaitingReason::Arriving
            && self.is_delivery_paused
        {
            waiting.reason = WaitingReason::Paused;
        }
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
            waiting,
        })
    }

    async fn photo(
        &self,
        actor: &Actor,
        owner: PhotoOwner,
        id: Uuid,
    ) -> Result<PhotoView, UseCaseError> {
        find(self.album(actor, owner).await?, id)
    }

    async fn photo_to_write<'a>(
        &self,
        actor: &'a Actor,
        owner: PhotoOwner,
        id: Uuid,
    ) -> Result<(Writer<'a>, Photo), UseCaseError> {
        let writer = self.writer(actor, owner).await?;
        let album = self.album_of(actor.workspace_id(), owner).await?;
        Ok((writer, find(album, id)?.photo))
    }
}

fn find(album: AlbumView, id: Uuid) -> Result<PhotoView, UseCaseError> {
    let mut photos = album.photos.into_iter();
    photos
        .find(|shown| shown.photo.record().id == id)
        .ok_or(UseCaseError::NotFound("photo"))
}

pub(super) async fn addresses(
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
pub(super) async fn erase_files(storage: &dyn Storage, photo: &Photo) {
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
