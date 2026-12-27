use std::sync::Arc;

use shared_kernel::UseCaseError;

use crate::application::door::{OpenSite, PublicDoor};
use crate::application::ports::SiteListings;
use crate::enterprise::value_objects::listing_code::{number_at_the_end, slug};
use crate::enterprise::value_objects::{SiteBase, SitePage};

pub struct ResolveRequest {
    pub address: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Found { path: String, is_indexed: bool },
    Moved { path: String },
    NotFound,
}

pub struct ResolveUseCase {
    door: PublicDoor,
    listings: Arc<dyn SiteListings>,
}

impl ResolveUseCase {
    pub fn new(door: PublicDoor, listings: Arc<dyn SiteListings>) -> Self {
        Self { door, listings }
    }

    pub async fn handle(&self, request: ResolveRequest) -> Result<Resolution, UseCaseError> {
        let open = match self.door.by_address(&request.address).await {
            Err(UseCaseError::NotFound(_)) => return Ok(Resolution::NotFound),
            open => open?,
        };
        let OpenSite { site, .. } = open;
        let (Some(asked), Some(address)) = (SitePage::parse(&request.path), site.address) else {
            return Ok(Resolution::NotFound);
        };
        let page = match &asked {
            SitePage::Listing(text) => {
                let Some(slug) = self.current_slug(site.workspace_id, text).await? else {
                    return Ok(Resolution::NotFound);
                };
                SitePage::Listing(slug)
            }
            page => page.clone(),
        };
        let path = SiteBase::of(&address).link(&page);
        if page != asked || request.address != address.as_str() {
            return Ok(Resolution::Moved { path });
        }
        let is_indexed = self.door.is_indexed() && !page.is_filtered();
        Ok(Resolution::Found { path, is_indexed })
    }

    async fn current_slug(
        &self,
        workspace_id: uuid::Uuid,
        text: &str,
    ) -> Result<Option<String>, UseCaseError> {
        let Some(number) = number_at_the_end(text) else {
            return Ok(None);
        };
        let listing = self.listings.find(workspace_id, number).await?;
        Ok(listing.map(|listing| slug(&listing.card.title, number)))
    }
}
