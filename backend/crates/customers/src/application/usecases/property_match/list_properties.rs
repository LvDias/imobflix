use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::require_properties;
use crate::application::ports::{PropertyDirectory, PropertyOffer};
use crate::application::repositories::traits::PropertySearchRepository;

pub struct ListMatchingPropertiesRequest {
    pub contact_id: Uuid,
    pub page: PageRequest,
}

pub struct ListMatchingPropertiesResponse {
    pub data: Vec<PropertyOffer>,
    pub meta: PageMeta,
}

pub struct ListMatchingPropertiesUseCase {
    property_search_repository: Arc<dyn PropertySearchRepository>,
    property_directory: Arc<dyn PropertyDirectory>,
}

impl ListMatchingPropertiesUseCase {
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
        request: ListMatchingPropertiesRequest,
    ) -> Result<ListMatchingPropertiesResponse, UseCaseError> {
        actor.require("customer:read")?;
        actor.require("property:read")?;
        require_properties(&*self.property_directory, actor)?;

        let stored = self
            .property_search_repository
            .find(actor.into(), request.contact_id)
            .await?;
        let (data, total) = match stored.filter(|stored| stored.search.is_filled()) {
            Some(stored) => {
                self.property_directory
                    .wanted(actor, &stored.search, request.page)
                    .await?
            }
            None => (Vec::new(), 0),
        };

        Ok(ListMatchingPropertiesResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}
