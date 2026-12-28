use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_properties;
use crate::application::ports::PropertyDirectory;
use crate::application::repositories::traits::{PropertySearchRepository, StoredPropertySearch};

pub struct GetPropertySearchRequest {
    pub contact_id: Uuid,
}

pub struct GetPropertySearchResponse {
    pub data: Option<StoredPropertySearch>,
}

pub struct GetPropertySearchUseCase {
    property_search_repository: Arc<dyn PropertySearchRepository>,
    property_directory: Arc<dyn PropertyDirectory>,
}

impl GetPropertySearchUseCase {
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
        request: GetPropertySearchRequest,
    ) -> Result<GetPropertySearchResponse, UseCaseError> {
        actor.require("customer:read")?;
        require_properties(&*self.property_directory, actor)?;

        let data = self
            .property_search_repository
            .find(actor.into(), request.contact_id)
            .await?;

        Ok(GetPropertySearchResponse { data })
    }
}
