use std::sync::Arc;

use shared_kernel::{OpenedFile, UseCaseError};
use uuid::Uuid;

use crate::application::door::{OpenSite, PublicDoor, no_site};
use crate::application::pages::{
    ListedPage, ListingWithSimilar, ListingsRequest, ShownHome, SitePages,
};
use crate::application::portraits::{ImageRoom, PortraitFiles};
use crate::application::ports::{ListingAddress, Purpose, SiteListings};

pub struct PublicSite {
    pub open: OpenSite,
    pub home: ShownHome,
}

pub struct SiteMap {
    pub purposes: Vec<(Purpose, u64)>,
    pub listings: Vec<ListingAddress>,
}

/// What a visitor reads. Without an actor on purpose: the answer is the same for everybody.
pub struct PublicReading {
    pub door: PublicDoor,
    pub pages: SitePages,
    pub listings: Arc<dyn SiteListings>,
    pub portraits: PortraitFiles,
    pub room: ImageRoom,
}

impl PublicReading {
    pub async fn home(&self, address: &str) -> Result<PublicSite, UseCaseError> {
        let open = self.door.by_address(address).await?;
        let home = self.pages.home(&open.site, &open.broker).await?;
        Ok(PublicSite { open, home })
    }

    pub async fn list(
        &self,
        address: &str,
        request: impl FnOnce() -> Result<ListingsRequest, UseCaseError> + Send,
    ) -> Result<ListedPage, UseCaseError> {
        let open = self.door.by_address(address).await?;
        self.pages.list(open.site.workspace_id, request()?).await
    }

    pub async fn listing(
        &self,
        address: &str,
        code: &str,
    ) -> Result<ListingWithSimilar, UseCaseError> {
        let open = self.door.by_address(address).await?;
        self.pages.listing(open.site.workspace_id, code).await
    }

    pub async fn map(&self, address: &str) -> Result<SiteMap, UseCaseError> {
        let open = self.door.by_address(address).await?;
        if !self.door.is_indexed() {
            return Err(no_site());
        }
        let workspace_id = open.site.workspace_id;
        Ok(SiteMap {
            purposes: self.listings.counts(workspace_id).await?.purposes,
            listings: self.listings.addresses(workspace_id).await?,
        })
    }

    pub async fn photo(&self, public_key: Uuid, width: u32) -> Result<OpenedFile, UseCaseError> {
        self.door.require_switch()?;
        let account = self.listings.account_of_photo(public_key).await?;
        self.door.by_account(account.unwrap_or_default()).await?;
        let _place = self.room.enter()?;
        let photo = self.listings.photo(public_key, width).await?;
        photo.ok_or_else(no_site)
    }

    pub async fn portrait(&self, key: Uuid, width: u32) -> Result<OpenedFile, UseCaseError> {
        let open = self.door.by_portrait(key).await?;
        self.portraits.open(&open.site, width).await
    }
}
