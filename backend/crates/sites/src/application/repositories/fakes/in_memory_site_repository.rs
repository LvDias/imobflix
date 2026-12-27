use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::SiteRepository;
use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::SiteAddress;

#[derive(Default)]
struct Stored {
    sites: Vec<Site>,
    addresses: Vec<(SiteAddress, Uuid)>,
    events: Vec<OutboxEvent>,
    winner: Option<Site>,
    queries: Vec<&'static str>,
}

#[derive(Default)]
pub struct InMemorySiteRepository(Mutex<Stored>);

impl InMemorySiteRepository {
    pub fn put(&self, site: Site) {
        let mut stored = self.0.lock().unwrap();
        if let Some(address) = &site.address {
            let row = (address.clone(), site.workspace_id);
            stored.addresses.push(row);
        }
        stored
            .sites
            .retain(|one| one.workspace_id != site.workspace_id);
        stored.sites.push(site);
    }

    pub fn site(&self, workspace_id: Uuid) -> Option<Site> {
        self.find_one(|site| site.workspace_id == workspace_id)
    }

    pub fn forget(&self, workspace_id: Uuid) {
        let mut stored = self.0.lock().unwrap();
        stored.sites.retain(|one| one.workspace_id != workspace_id);
        stored.addresses.retain(|(_, one)| *one != workspace_id);
    }

    /// `winner` is stored right before it, by somebody else.
    pub fn lose_the_next_save(&self, winner: Site) {
        self.0.lock().unwrap().winner = Some(winner);
    }

    pub fn take_events(&self) -> Vec<OutboxEvent> {
        std::mem::take(&mut self.0.lock().unwrap().events)
    }

    pub fn take_queries(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.0.lock().unwrap().queries)
    }

    fn asked(&self, query: &'static str) {
        self.0.lock().unwrap().queries.push(query);
    }

    fn find_one(&self, is_it: impl Fn(&Site) -> bool) -> Option<Site> {
        let stored = self.0.lock().unwrap();
        stored.sites.iter().find(|site| is_it(site)).cloned()
    }

    fn store(&self, site: &Site, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let winner = self.0.lock().unwrap().winner.take();
        winner.into_iter().for_each(|winner| self.put(winner));
        let stored = self.site(site.workspace_id);
        if stored.map_or(0, |site| site.version) != site.version - 1 {
            return Err(UseCaseError::Conflict("site".into()));
        }
        self.put(site.clone());
        self.0.lock().unwrap().events.push(event.clone());
        Ok(())
    }
}

#[async_trait]
impl SiteRepository for InMemorySiteRepository {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Site>, UseCaseError> {
        self.asked("site");
        Ok(self.site(workspace_id))
    }

    async fn find_by_address(&self, address: &SiteAddress) -> Result<Option<Site>, UseCaseError> {
        self.asked("site");
        let stored = self.0.lock().unwrap();
        let mut rows = stored.addresses.iter();
        let account = rows.find(|(one, _)| one == address).map(|(_, id)| *id);
        drop(stored);
        Ok(account.and_then(|account| self.site(account)))
    }

    async fn find_by_portrait(&self, key: Uuid) -> Result<Option<Site>, UseCaseError> {
        self.asked("site");
        Ok(self.find_one(|site| site.portrait.as_ref().is_some_and(|one| one.key == key)))
    }

    async fn available(
        &self,
        workspace_id: Uuid,
        addresses: &[SiteAddress],
    ) -> Result<Vec<SiteAddress>, UseCaseError> {
        let stored = self.0.lock().unwrap();
        let is_taken = |address: &SiteAddress| {
            let mut rows = stored.addresses.iter();
            rows.any(|(one, account)| one == address && *account != workspace_id)
        };
        let free = addresses.iter().filter(|address| !is_taken(address));
        Ok(free.cloned().collect())
    }

    async fn save(&self, site: &Site, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.store(site, event)
    }

    async fn save_look(&self, site: &Site, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.store(site, event)
    }

    async fn save_address(&self, site: &Site, event: &OutboxEvent) -> Result<bool, UseCaseError> {
        let address = site.address.clone().unwrap();
        if self
            .available(site.workspace_id, &[address])
            .await?
            .is_empty()
        {
            return Ok(false);
        }
        self.store(site, event)?;
        Ok(true)
    }

    async fn record(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.0.lock().unwrap().events.push(event.clone());
        Ok(())
    }
}
