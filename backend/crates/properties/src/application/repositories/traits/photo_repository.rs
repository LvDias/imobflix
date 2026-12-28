use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::PreparedVersion;
use crate::application::scope::{SeenBy, Writer};
use crate::enterprise::entities::{Photo, PhotoLogo};
use crate::enterprise::value_objects::{PhotoKind, PhotoOwner};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoAlbum {
    pub version: i64,
    pub photos: Vec<Photo>,
    pub waiting: Option<PhotosWaiting>,
}

/// Photos of a property that arrived from an agency before them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhotosWaiting {
    pub count: i64,
    pub reason: WaitingReason,
}

/// The one the person can act on, when there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitingReason {
    Arriving,
    /// Nothing arrives from an agency for now. The repository does not know it.
    Paused,
    /// Of the account.
    NoSpace,
    TooMany,
}

pub struct PhotoOrder {
    pub version: i64,
    pub ids: Vec<Uuid>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Registered {
    New,
    Repeated(Uuid),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recorded {
    Saved,
    /// Its owner takes no photos now, or somebody else already recorded them.
    Ignored,
    /// Nothing points to the files any more.
    PhotoGone,
}

/// A photo to prepare, whose turn it is.
pub struct TakenPhoto {
    pub photo: Photo,
    pub attempts: i16,
    /// The one of its account now. A floor plan has none.
    pub logo: PhotoLogo,
}

/// The versions of the logo of a photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhotoLogoVersions {
    pub shown: i32,
    /// The last one that was drawn or given up.
    pub ended: i32,
    /// The versions on the screen are the same at least since then. None while it is not ready.
    pub since: Option<OffsetDateTime>,
}

/// Of the ready photos of an account that carry its logo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogoProgress {
    pub total: i64,
    pub waiting: i64,
    /// Given up: they show another logo, or none, until the next change.
    pub failed: i64,
}

pub struct PhotoLogoChange {
    /// The one that the person read.
    pub version: i32,
    /// None removes it.
    pub storage_key: Option<String>,
}

#[async_trait]
pub trait PhotoRepository: Send + Sync {
    async fn album(
        &self,
        workspace_id: Uuid,
        owner: PhotoOwner,
    ) -> Result<PhotoAlbum, UseCaseError>;
    async fn check_room(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
    ) -> Result<Registered, UseCaseError>;
    async fn register(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<Registered, UseCaseError>;
    /// The first ready photo of each one that has some.
    async fn covers(
        &self,
        seen: SeenBy,
        kind: PhotoKind,
        owner_ids: &[Uuid],
    ) -> Result<Vec<Photo>, UseCaseError>;
    async fn reorder(
        &self,
        writer: &Writer<'_>,
        owner: PhotoOwner,
        order: PhotoOrder,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
    async fn set_caption(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        caption: Option<String>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
    /// Only a photo that failed. The others stay as they are.
    async fn prepare_again(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
    async fn remove(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError>;
    /// Any account: only the job that prepares photos calls it. The new ones first, and then the ready ones that
    /// show another logo.
    async fn take_next(&self) -> Result<Option<TakenPhoto>, UseCaseError>;
    /// With the logo that `photo` says, unless a ready one already has a newer one.
    async fn record_versions(
        &self,
        photo: &Photo,
        versions: &[PreparedVersion],
    ) -> Result<Recorded, UseCaseError>;
    /// Not the fault of the photo: this time does not count, and the next one waits as long as it already waited.
    async fn postpone(&self, photo: &Photo) -> Result<(), UseCaseError>;
    /// A new photo fails. A ready one stays as it was, and does not wait for the logo that `photo` says any more.
    async fn record_failure(&self, photo: &Photo) -> Result<(), UseCaseError>;
    /// Of every account, originals and versions.
    async fn used_bytes(&self) -> Result<i64, UseCaseError>;
    /// Every account that has or had a property, a development or a logo.
    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError>;
    /// By the folder of each photo.
    async fn logo_versions(
        &self,
        workspace_id: Uuid,
    ) -> Result<HashMap<Uuid, PhotoLogoVersions>, UseCaseError>;
    async fn logo(&self, workspace_id: Uuid) -> Result<PhotoLogo, UseCaseError>;
    async fn logo_progress(
        &self,
        workspace_id: Uuid,
        logo_version: i32,
    ) -> Result<LogoProgress, UseCaseError>;
    /// Gives the file that it replaced.
    async fn change_logo(
        &self,
        actor: &Actor,
        change: &PhotoLogoChange,
        audit: OutboxEvent,
    ) -> Result<Option<String>, UseCaseError>;
}
