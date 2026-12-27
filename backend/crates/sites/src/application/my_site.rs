use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Date;

use super::audit::{LookStep, look_changed, site_changed};
use super::door::{OwnSite, is_open};
use super::look::LookNotice;
use super::pages::SitePages;
use super::ports::{Broker, ListingCounts, ListingDesk, SiteForm};
use super::repositories::traits::{SiteRepository, TemplateRepository};
use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::{LookOrigin, SiteAddress};

const DELETED: &str = "Modelo próprio, já apagado da lista";
const UNREADABLE: &str = "Modelo próprio, que não deu para ler";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteState {
    Off,
    On,
    Closed,
}

/// What became of the own template that the site has a copy of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyState {
    Current,
    Changed,
    /// Or it cannot be read any more: the site can only be saved as another one.
    Deleted,
}

pub struct MySite {
    pub site: Site,
    pub look_name: String,
    /// `None` with a ready template.
    pub copy_state: Option<CopyState>,
    pub broker: Broker,
    pub state: SiteState,
    pub suggested_address: Option<SiteAddress>,
    pub address_changes_left: u32,
    pub next_address_change_on: Option<Date>,
    pub has_active_form: bool,
    pub counts: ListingCounts,
    pub look_notices: Vec<LookNotice>,
    pub is_indexed: bool,
}

impl MySite {
    /// The profile has another photo now, or none.
    pub fn has_outdated_portrait(&self) -> bool {
        let portrait = self.site.portrait.as_ref();
        portrait.is_some_and(|portrait| Some(&portrait.source) != self.broker.photo_key.as_ref())
    }
}

/// What every route of "Meu site" answers with, and how each one saves.
#[derive(Clone)]
pub struct MySiteDesk {
    sites: Arc<dyn SiteRepository>,
    templates: Arc<dyn TemplateRepository>,
    forms: Arc<dyn SiteForm>,
    listings: Arc<dyn ListingDesk>,
    pages: SitePages,
    is_indexed: bool,
}

impl MySiteDesk {
    pub fn new(
        sites: Arc<dyn SiteRepository>,
        templates: Arc<dyn TemplateRepository>,
        forms: Arc<dyn SiteForm>,
        listings: Arc<dyn ListingDesk>,
        pages: SitePages,
        is_indexed: bool,
    ) -> Self {
        Self {
            sites,
            templates,
            forms,
            listings,
            pages,
            is_indexed,
        }
    }

    pub async fn show(&self, actor: &Actor, own: OwnSite) -> Result<MySite, UseCaseError> {
        let OwnSite { site, broker } = own;
        let has_active_form = self.has_active_form(&site).await?;
        let now = clock::now();
        let state = match site.is_on {
            false => SiteState::Off,
            true if is_open(&site, &broker, has_active_form) => SiteState::On,
            true => SiteState::Closed,
        };
        let (look_name, copy_state) = self.name_of_look(&site).await?;
        Ok(MySite {
            look_name,
            copy_state,
            state,
            suggested_address: self.suggest(&site, &broker).await?,
            address_changes_left: site.address_changes_left(now),
            next_address_change_on: site.next_address_change_on(now),
            has_active_form,
            counts: self.listings.counts(actor).await?,
            look_notices: self.pages.home(&site, &broker).await?.look.notices,
            is_indexed: self.is_indexed,
            site,
            broker,
        })
    }

    async fn name_of_look(&self, site: &Site) -> Result<(String, Option<CopyState>), UseCaseError> {
        let (id, version) = match site.look.from {
            LookOrigin::Ready(ready) => return Ok((ready.name().into(), None)),
            LookOrigin::Own { id, version } => (id, version),
        };
        let Some(template) = self.templates.find(site.workspace_id, id).await? else {
            let is_there = self.templates.version_of(site.workspace_id, id).await?;
            let name = if is_there.is_some() {
                UNREADABLE
            } else {
                DELETED
            };
            return Ok((name.into(), Some(CopyState::Deleted)));
        };
        // Another name alone is not another version. The colour that was copied is not kept, so one that the site
        // changed since then also counts here, and updating puts the one of the template back: the screen says so.
        let is_same = template.version == version
            || template.look.is_arranged_as(&site.look) && template.accent == site.accent;
        let state = match is_same {
            true => CopyState::Current,
            false => CopyState::Changed,
        };
        Ok((template.name, Some(state)))
    }

    pub async fn has_active_form(&self, site: &Site) -> Result<bool, UseCaseError> {
        Ok(self.forms.shown(site.workspace_id).await?.is_some())
    }

    /// Saves nothing when nothing changed. The address goes by `SiteRepository::save_address`, and the look by `save_look`.
    pub async fn save(
        &self,
        actor: &Actor,
        before: Site,
        after: Site,
    ) -> Result<Site, UseCaseError> {
        let Some(event) = site_changed(actor, &before, &after)? else {
            return Ok(before);
        };
        let after = after.next_version(clock::now());
        self.sites.save(&after, &event).await?;
        Ok(after)
    }

    pub async fn save_look(
        &self,
        actor: &Actor,
        before: Site,
        after: Site,
        step: LookStep,
    ) -> Result<Site, UseCaseError> {
        let Some(event) = look_changed(actor, &before, &after, step)? else {
            return Ok(before);
        };
        let after = after.next_version(clock::now());
        self.sites.save_look(&after, &event).await?;
        Ok(after)
    }

    async fn suggest(
        &self,
        site: &Site,
        broker: &Broker,
    ) -> Result<Option<SiteAddress>, UseCaseError> {
        let name = broker.professional_name.as_deref();
        let Some(name) = name.filter(|_| site.address.is_none()) else {
            return Ok(None);
        };
        let suggestions = SiteAddress::suggestions(name);
        let free = self
            .sites
            .available(site.workspace_id, &suggestions)
            .await?;
        Ok(free.into_iter().next())
    }
}
