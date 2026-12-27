use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::catalogue_reader_repository::MAX_PHOTO_WIDTH;
pub use crate::application::repositories::traits::catalogue_reader_repository::{
    OfferedAddress, OfferedCaptor, OfferedCard, OfferedCity, OfferedFilter, OfferedHold,
    OfferedPage, OfferedPhoto, OfferedPlaces, OfferedProperty, OfferedPropertyRepository,
    OfferedSort,
};
use crate::application::scope::CatalogueViewer;

/// What a broker sees of the properties that others offer. It never takes an `Actor`: whether the catalogue is on, and
/// who takes part, is of who makes the viewer.
#[derive(Clone)]
pub struct OfferedProperties {
    pub offers: Arc<dyn OfferedPropertyRepository>,
    storage: Arc<dyn Storage>,
}

impl OfferedProperties {
    pub fn new(offers: Arc<dyn OfferedPropertyRepository>, storage: Arc<dyn Storage>) -> Self {
        Self { offers, storage }
    }

    /// `None` also for the key of another offer, and for a width that the photo does not have or that is not shown.
    pub async fn photo(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
        catalogue_key: Uuid,
        width: u32,
    ) -> Result<Option<Vec<u8>>, UseCaseError> {
        let found = self.offers.stored_photo(viewer, offer_id, catalogue_key);
        let Some(photo) = found.await? else {
            return Ok(None);
        };
        let mut versions = photo.record().versions.iter();
        let version = versions.find(|one| one.width == width && width <= MAX_PHOTO_WIDTH);
        let Some(version) = version else {
            return Ok(None);
        };
        let key = photo.version_key(*version);
        self.storage.read(photo.record().workspace_id, &key).await
    }
}
