pub mod count;
pub mod get_draft;
pub mod highlight;
pub mod list;
pub mod prepare_portrait;
pub mod published;
pub mod save;
pub mod take_off;

use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError};
use uuid::Uuid;

use super::photo::addresses;
use super::property::{MANAGE_SITE, PropertyDesk};
use crate::application::repositories::traits::{ListingRow, SiteListingRepository};
use crate::enterprise::value_objects::PhotoVersion;

/// Its addresses are signed for a few minutes, only for who is in the panel.
pub type TemporaryImages = Vec<(PhotoVersion, String)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingRowView {
    pub row: ListingRow,
    pub cover: TemporaryImages,
}

#[derive(Clone)]
pub struct SiteListingDesk {
    pub property_desk: PropertyDesk,
    pub site_listing_repository: Arc<dyn SiteListingRepository>,
    pub storage: Arc<dyn Storage>,
}

impl SiteListingDesk {
    async fn view(&self, row: ListingRow) -> Result<ListingRowView, UseCaseError> {
        let cover = match &row.cover {
            Some(photo) => addresses(self.storage.as_ref(), photo).await?,
            None => Vec::new(),
        };
        Ok(ListingRowView { row, cover })
    }

    async fn row(&self, actor: &Actor, property_id: Uuid) -> Result<ListingRowView, UseCaseError> {
        let row = self
            .site_listing_repository
            .row(actor.workspace_id(), property_id)
            .await?;
        self.view(row.ok_or(UseCaseError::NotFound("property"))?)
            .await
    }
}

/// An agency has no site, as if it did not exist.
fn allow(actor: &Actor) -> Result<(), UseCaseError> {
    if actor.agency_member_id().is_some() {
        return Err(UseCaseError::NotFound("site"));
    }
    actor.require(MANAGE_SITE)
}

/// Everything of the panel, for who puts it behind the site.
pub struct SiteListingUseCases {
    pub count: count::CountSiteListingsUseCase,
    pub list: list::ListSiteListingsUseCase,
    pub get_draft: get_draft::GetSiteListingDraftUseCase,
    pub save: save::SaveSiteListingUseCase,
    pub take_off: take_off::TakeOffSiteListingUseCase,
    pub highlight: highlight::HighlightSiteListingsUseCase,
}

impl SiteListingUseCases {
    pub fn new(desk: &SiteListingDesk) -> Self {
        Self {
            count: count::CountSiteListingsUseCase::new(desk.clone()),
            list: list::ListSiteListingsUseCase::new(desk.clone()),
            get_draft: get_draft::GetSiteListingDraftUseCase::new(desk.clone()),
            save: save::SaveSiteListingUseCase::new(desk.clone()),
            take_off: take_off::TakeOffSiteListingUseCase::new(desk.clone()),
            highlight: highlight::HighlightSiteListingsUseCase::new(desk.clone()),
        }
    }
}
