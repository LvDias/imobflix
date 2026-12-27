use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::ports::{Broker, BrokerDirectory, ShownForm, SiteForm};
use super::repositories::traits::SiteRepository;
use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::SiteAddress;

const PERMISSION: &str = "workspace:write";

/// `BROKER_SITES_WORKSPACES`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SiteAccounts {
    /// Empty: nobody has a site.
    Only(BTreeSet<Uuid>),
    /// `*`: every individual account has the panel, and its site opens once our team checked the CRECI of its owner,
    /// which the `BrokerDirectory` says in what is missing.
    Checked,
}

impl Default for SiteAccounts {
    fn default() -> Self {
        Self::Only(BTreeSet::new())
    }
}

/// What the server lets, before anything of an account.
#[derive(Debug, Clone, Default)]
pub struct SiteSwitches {
    /// `BROKER_SITES_ENABLED` and `PROPERTIES_ENABLED`.
    pub is_enabled: bool,
    pub accounts: SiteAccounts,
    /// `BROKER_SITES_INDEXED`.
    pub is_indexed: bool,
}

impl SiteSwitches {
    pub fn let_in(&self, workspace_id: Uuid) -> bool {
        self.is_enabled
            && match &self.accounts {
                SiteAccounts::Only(accounts) => accounts.contains(&workspace_id),
                SiteAccounts::Checked => true,
            }
    }
}

/// The same for every reason, so that nobody finds out which one it is.
pub fn no_site() -> UseCaseError {
    UseCaseError::NotFound("site")
}

/// The rule of what the public sees, once the switches let the account in. `has_form`: it takes requests now.
pub fn is_open(site: &Site, broker: &Broker, has_form: bool) -> bool {
    site.is_on
        && site.address.is_some()
        && broker.professional_name.is_some()
        && broker.creci.is_some()
        && broker.missing.is_empty()
        && (site.whatsapp.is_some() || has_form)
}

pub struct OpenSite {
    pub site: Site,
    pub broker: Broker,
    pub form: Option<ShownForm>,
}

/// Every public answer comes through here, at each reading.
#[derive(Clone)]
pub struct PublicDoor {
    switches: Arc<SiteSwitches>,
    sites: Arc<dyn SiteRepository>,
    brokers: Arc<dyn BrokerDirectory>,
    forms: Arc<dyn SiteForm>,
}

impl PublicDoor {
    pub fn new(
        switches: Arc<SiteSwitches>,
        sites: Arc<dyn SiteRepository>,
        brokers: Arc<dyn BrokerDirectory>,
        forms: Arc<dyn SiteForm>,
    ) -> Self {
        Self {
            switches,
            sites,
            brokers,
            forms,
        }
    }

    pub fn is_indexed(&self) -> bool {
        self.switches.is_indexed
    }

    /// By the address of now, or by one that it had.
    pub async fn by_address(&self, address: &str) -> Result<OpenSite, UseCaseError> {
        let address = SiteAddress::parse(address).map_err(|_| no_site())?;
        self.require_switch()?;
        self.open(self.sites.find_by_address(&address).await?).await
    }

    pub async fn by_account(&self, workspace_id: Uuid) -> Result<OpenSite, UseCaseError> {
        self.require_switch()?;
        self.open(self.sites.find(workspace_id).await?).await
    }

    pub async fn by_portrait(&self, portrait_key: Uuid) -> Result<OpenSite, UseCaseError> {
        self.require_switch()?;
        self.open(self.sites.find_by_portrait(portrait_key).await?)
            .await
    }

    pub fn require_switch(&self) -> Result<(), UseCaseError> {
        if self.switches.is_enabled {
            Ok(())
        } else {
            Err(no_site())
        }
    }

    /// Without a site it asks the same questions, about nobody: the time of the answer does not say why it is closed.
    async fn open(&self, site: Option<Site>) -> Result<OpenSite, UseCaseError> {
        let site = site.filter(|site| site.is_on && self.switches.let_in(site.workspace_id));
        let workspace_id = site.as_ref().map_or(Uuid::nil(), |site| site.workspace_id);
        let broker = self.brokers.find(workspace_id).await?;
        let form = self.forms.shown(workspace_id).await?;
        let (Some(site), Some(broker)) = (site, broker) else {
            return Err(no_site());
        };
        if !is_open(&site, &broker, form.is_some()) {
            return Err(no_site());
        }
        Ok(OpenSite { site, broker, form })
    }
}

pub struct OwnSite {
    /// One with version zero when nothing was saved yet.
    pub site: Site,
    pub broker: Broker,
}

/// Every route of the panel comes through here.
#[derive(Clone)]
pub struct PanelDoor {
    switches: Arc<SiteSwitches>,
    sites: Arc<dyn SiteRepository>,
    brokers: Arc<dyn BrokerDirectory>,
}

impl PanelDoor {
    pub fn new(
        switches: Arc<SiteSwitches>,
        sites: Arc<dyn SiteRepository>,
        brokers: Arc<dyn BrokerDirectory>,
    ) -> Self {
        Self {
            switches,
            sites,
            brokers,
        }
    }

    pub fn require_account(&self, actor: &Actor) -> Result<(), UseCaseError> {
        let is_individual = actor.agency_member_id().is_none();
        if is_individual && self.switches.let_in(actor.workspace_id()) {
            Ok(())
        } else {
            Err(no_site())
        }
    }

    pub async fn open(&self, actor: &Actor) -> Result<OwnSite, UseCaseError> {
        let workspace_id = actor.workspace_id();
        self.require_account(actor)?;
        actor.require(PERMISSION)?;
        let broker = self.brokers.find(workspace_id).await?;
        let broker = broker.ok_or_else(no_site)?;
        let site = self.sites.find(workspace_id).await?;
        let site =
            site.unwrap_or_else(|| Site::not_saved(workspace_id, broker.user_id, clock::now()));
        Ok(OwnSite { site, broker })
    }
}
