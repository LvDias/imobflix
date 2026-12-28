use std::sync::Arc;

use shared_kernel::{Actor, OpenedFile, UseCaseError};
use uuid::Uuid;

use crate::application::audit::{ReadPart, site_read};
use crate::application::door::{OwnSite, PanelDoor, no_site};
use crate::application::pages::{
    ListedPage, ListingWithSimilar, ListingsRequest, ShownHome, SitePages,
};
use crate::application::portraits::{ImageRoom, PortraitFiles};
use crate::application::ports::{ShownForm, SiteForm, SiteListings};
use crate::application::repositories::traits::{SiteRepository, TemplateRepository};
use crate::application::usecases::site::change_look::ChosenTemplate;
use crate::application::usecases::template::own_template;
use crate::enterprise::value_objects::{Accent, Look};

pub enum PreviewedLook {
    /// The one that the site has.
    OfTheSite,
    Template(ChosenTemplate),
    /// Not saved yet. A photo that is not on the site is missing in it, as it would be in a site.
    Draft(Look, Accent),
}

pub struct SitePreview {
    pub own: OwnSite,
    pub form: Option<ShownForm>,
    pub home: ShownHome,
}

/// What the public would get with the site on, only for who takes care of it.
pub struct PreviewUseCase {
    pub door: PanelDoor,
    pub sites: Arc<dyn SiteRepository>,
    pub templates: Arc<dyn TemplateRepository>,
    pub pages: SitePages,
    pub forms: Arc<dyn SiteForm>,
    pub listings: Arc<dyn SiteListings>,
    pub portraits: PortraitFiles,
    pub room: ImageRoom,
}

impl PreviewUseCase {
    /// With another template, to see it before choosing: nothing is saved.
    pub async fn home(
        &self,
        actor: &Actor,
        look: PreviewedLook,
    ) -> Result<SitePreview, UseCaseError> {
        let mut own = self.open(actor).await?;
        match look {
            PreviewedLook::OfTheSite => {}
            PreviewedLook::Template(ChosenTemplate::Ready(ready)) => own.site.look = ready.look(),
            PreviewedLook::Template(ChosenTemplate::Own(id)) => {
                let template = own_template(self.templates.as_ref(), actor, id).await?;
                own.site = own.site.with_template(&template);
            }
            PreviewedLook::Draft(look, accent) => {
                own.site.look = look;
                own.site.accent = accent;
            }
        }
        let home = self.pages.home(&own.site, &own.broker).await?;
        Ok(SitePreview {
            form: self.forms.shown(actor.workspace_id()).await?,
            own,
            home,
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
    ) -> Result<OpenedFile, UseCaseError> {
        self.door.open(actor).await?;
        let account = self.listings.account_of_photo(public_key).await?;
        if account != Some(actor.workspace_id()) {
            return Err(no_site());
        }
        let _place = self.room.enter()?;
        let photo = self.listings.photo(public_key, width).await?;
        photo.ok_or_else(no_site)
    }

    pub async fn portrait(&self, actor: &Actor, width: u32) -> Result<OpenedFile, UseCaseError> {
        let own = self.door.open(actor).await?;
        self.portraits.open(&own.site, width).await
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
