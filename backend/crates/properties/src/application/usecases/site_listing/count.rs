use shared_kernel::{Actor, UseCaseError};

use super::{SiteListingDesk, allow};
use crate::application::repositories::traits::ListingCounts;

pub struct CountSiteListingsUseCase {
    desk: SiteListingDesk,
}

impl CountSiteListingsUseCase {
    pub fn new(desk: SiteListingDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListingCounts, UseCaseError> {
        allow(actor)?;
        self.desk
            .site_listing_repository
            .counts(actor.workspace_id())
            .await
    }
}
