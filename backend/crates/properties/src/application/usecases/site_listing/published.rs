use std::sync::Arc;

use shared_kernel::{OpenedFile, PageRequest, Storage, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    FoundListings, KeyedPhoto, ListingAddress, ListingCard, ListingFilter, ShownCounts,
    SiteListing, SiteListingRepository,
};

/// What the public sees of the properties. It never takes an `Actor`: whether the site is on is of who calls.
#[derive(Clone)]
pub struct PublishedListings {
    site_listing_repository: Arc<dyn SiteListingRepository>,
    storage: Arc<dyn Storage>,
}

impl PublishedListings {
    pub fn new(
        site_listing_repository: Arc<dyn SiteListingRepository>,
        storage: Arc<dyn Storage>,
    ) -> Self {
        Self {
            site_listing_repository,
            storage,
        }
    }

    pub async fn counts(&self, workspace_id: Uuid) -> Result<ShownCounts, UseCaseError> {
        self.site_listing_repository
            .shown_counts(workspace_id)
            .await
    }

    pub async fn page(
        &self,
        workspace_id: Uuid,
        filter: &ListingFilter,
        page: PageRequest,
    ) -> Result<FoundListings, UseCaseError> {
        self.site_listing_repository
            .page(workspace_id, filter, page)
            .await
    }

    pub async fn find(
        &self,
        workspace_id: Uuid,
        code_number: i32,
    ) -> Result<Option<SiteListing>, UseCaseError> {
        self.site_listing_repository
            .find(workspace_id, code_number)
            .await
    }

    /// Others of the same district, with a purpose in common.
    pub async fn similar(
        &self,
        workspace_id: Uuid,
        code_number: i32,
        limit: u32,
    ) -> Result<Vec<ListingCard>, UseCaseError> {
        self.site_listing_repository
            .similar(workspace_id, code_number, limit)
            .await
    }

    /// Whether they were chosen. Without any, they are the last ones published.
    pub async fn highlights(
        &self,
        workspace_id: Uuid,
    ) -> Result<(bool, Vec<ListingCard>), UseCaseError> {
        self.site_listing_repository.highlights(workspace_id).await
    }

    pub async fn addresses(&self, workspace_id: Uuid) -> Result<Vec<ListingAddress>, UseCaseError> {
        self.site_listing_repository.addresses(workspace_id).await
    }

    /// Without the ones of another account, and with what the public sees of the rest.
    pub async fn keyed_photos(
        &self,
        workspace_id: Uuid,
        public_keys: &[Uuid],
    ) -> Result<Vec<KeyedPhoto>, UseCaseError> {
        self.site_listing_repository
            .keyed_photos(workspace_id, public_keys)
            .await
    }

    /// Of which account a photo is, before its file is read.
    pub async fn account_of_photo(&self, public_key: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        self.site_listing_repository
            .account_of_photo(public_key)
            .await
    }

    /// `None` when the listing is out, or the photo does not have this width.
    pub async fn photo(
        &self,
        public_key: Uuid,
        width: u32,
    ) -> Result<Option<OpenedFile>, UseCaseError> {
        let found = self.site_listing_repository.shown_photo(public_key).await?;
        let Some(photo) = found else { return Ok(None) };
        let mut versions = photo.record().versions.iter();
        let Some(version) = versions.find(|version| version.width == width) else {
            return Ok(None);
        };
        let key = photo.version_key(*version);
        self.storage.open(photo.record().workspace_id, &key).await
    }
}
