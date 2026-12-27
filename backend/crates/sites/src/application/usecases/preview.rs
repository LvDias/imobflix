use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::{ReadPart, site_read};
use crate::application::door::{OwnSite, PanelDoor, no_site};
use crate::application::pages::{ListedPage, ListingWithSimilar, ListingsRequest, SitePages};
use crate::application::portraits::{ImageRoom, PortraitFiles};
use crate::application::ports::{Highlights, ShownCounts, ShownForm, SiteForm, SiteListings};
use crate::application::repositories::traits::SiteRepository;

pub struct SitePreview {
    pub own: OwnSite,
    pub form: Option<ShownForm>,
    pub counts: ShownCounts,
    pub highlights: Highlights,
}

/// What the public would get with the site on, only for who takes care of it.
pub struct PreviewUseCase {
    pub door: PanelDoor,
    pub sites: Arc<dyn SiteRepository>,
    pub pages: SitePages,
    pub forms: Arc<dyn SiteForm>,
    pub listings: Arc<dyn SiteListings>,
    pub portraits: PortraitFiles,
    pub room: ImageRoom,
}

impl PreviewUseCase {
    pub async fn home(&self, actor: &Actor) -> Result<SitePreview, UseCaseError> {
        let own = self.open(actor).await?;
        let (counts, highlights) = self.pages.home(actor.workspace_id()).await?;
        Ok(SitePreview {
            form: self.forms.shown(actor.workspace_id()).await?,
            own,
            counts,
            highlights,
        })
    }

    pub async fn list(
        &self,
        actor: &Actor,
        request: ListingsRequest,
    ) -> Result<ListedPage, UseCaseError> {
        self.open(actor).await?;
        self.pages.list(actor.workspace_id(), request).await
    }

    pub async fn listing(
        &self,
        actor: &Actor,
        code: &str,
    ) -> Result<ListingWithSimilar, UseCaseError> {
        self.open(actor).await?;
        self.pages.listing(actor.workspace_id(), code).await
    }

    pub async fn photo(
        &self,
        actor: &Actor,
        public_key: Uuid,
        width: u32,
    ) -> Result<Vec<u8>, UseCaseError> {
        self.door.open(actor).await?;
        let account = self.listings.account_of_photo(public_key).await?;
        if account != Some(actor.workspace_id()) {
            return Err(no_site());
        }
        let _place = self.room.enter()?;
        let photo = self.listings.photo(public_key, width).await?;
        photo.ok_or_else(no_site)
    }

    pub async fn portrait(&self, actor: &Actor, width: u32) -> Result<Vec<u8>, UseCaseError> {
        let own = self.door.open(actor).await?;
        self.portraits.read(&own.site, width).await
    }

    /// The images are not recorded: they come with a page that was.
    async fn open(&self, actor: &Actor) -> Result<OwnSite, UseCaseError> {
        let own = self.door.open(actor).await?;
        if own.site.version > 0 {
            let event = site_read(actor, &own.site, ReadPart::Preview)?;
            self.sites.record(&event).await?;
        }
        Ok(own)
    }
}
