use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::require_properties;
use crate::application::ports::PropertyDirectory;
use crate::application::repositories::traits::{PropertySearchRepository, SearchingContact};

pub struct ListMatchingContactsRequest {
    pub property_id: Uuid,
    pub page: PageRequest,
}

pub struct ListMatchingContactsResponse {
    pub data: Vec<SearchingContact>,
    /// False for one that is not offered now: nobody is counted for it.
    pub is_available: bool,
    pub meta: PageMeta,
}

pub struct ListMatchingContactsUseCase {
    property_search_repository: Arc<dyn PropertySearchRepository>,
    property_directory: Arc<dyn PropertyDirectory>,
}

impl ListMatchingContactsUseCase {
    pub fn new(
        property_search_repository: Arc<dyn PropertySearchRepository>,
        property_directory: Arc<dyn PropertyDirectory>,
    ) -> Self {
        Self {
            property_search_repository,
            property_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMatchingContactsRequest,
    ) -> Result<ListMatchingContactsResponse, UseCaseError> {
        actor.require("customer:read")?;
        actor.require("property:read")?;
        require_properties(&*self.property_directory, actor)?;

        let offer = self
            .property_directory
            .offer(actor, request.property_id)
            .await?
            .ok_or(UseCaseError::NotFound("property"))?;
        let (data, total) = if offer.is_available {
            self.property_search_repository
                .list_searching(actor.into(), &offer, request.page)
                .await?
        } else {
            (Vec::new(), 0)
        };

        Ok(ListMatchingContactsResponse {
            data,
            is_available: offer.is_available,
            meta: request.page.meta(total),
        })
    }
}
