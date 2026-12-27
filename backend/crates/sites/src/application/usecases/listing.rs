use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::door::PanelDoor;
use crate::application::ports::{
    ListingDesk, ListingDraft, ListingRow, ListingRowFilter, SaveListing,
};
use crate::enterprise::value_objects::require_finished;

pub struct ListMyListingsResponse {
    pub data: Vec<ListingRow>,
    pub meta: PageMeta,
}

/// "Imóveis no site". Each rule of a property, and its audit, are behind the port: here is only who may come in.
pub struct MyListingsUseCase {
    door: PanelDoor,
    desk: Arc<dyn ListingDesk>,
}

impl MyListingsUseCase {
    pub fn new(door: PanelDoor, desk: Arc<dyn ListingDesk>) -> Self {
        Self { door, desk }
    }

    pub async fn list(
        &self,
        actor: &Actor,
        filter: ListingRowFilter,
        (page, per_page): (Option<u32>, Option<u32>),
    ) -> Result<ListMyListingsResponse, UseCaseError> {
        self.door.open(actor).await?;
        let page = PageRequest::new(page, per_page)?;
        let (data, total) = self.desk.list(actor, &filter, page).await?;
        Ok(ListMyListingsResponse {
            data,
            meta: page.meta(total),
        })
    }

    pub async fn draft(
        &self,
        actor: &Actor,
        property_id: Uuid,
    ) -> Result<ListingDraft, UseCaseError> {
        self.door.open(actor).await?;
        self.desk.draft(actor, property_id).await
    }

    pub async fn save(
        &self,
        actor: &Actor,
        listing: SaveListing,
    ) -> Result<ListingRow, UseCaseError> {
        self.door.open(actor).await?;
        // Also with the site off: turning it on does not read each property again.
        require_finished("title", listing.title.as_deref())?;
        require_finished("description", listing.description.as_deref())?;
        for photo in &listing.photos {
            require_finished("photos", photo.caption.as_deref())?;
        }
        self.desk.save(actor, listing).await
    }

    pub async fn take_off(
        &self,
        actor: &Actor,
        property_id: Uuid,
        version: i64,
    ) -> Result<ListingRow, UseCaseError> {
        self.door.open(actor).await?;
        self.desk.take_off(actor, property_id, version).await
    }

    pub async fn highlight(
        &self,
        actor: &Actor,
        property_ids: &[Uuid],
    ) -> Result<(), UseCaseError> {
        self.door.open(actor).await?;
        self.desk.highlight(actor, property_ids).await
    }
}
