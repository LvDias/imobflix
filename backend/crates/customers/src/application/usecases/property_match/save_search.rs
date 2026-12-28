use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_properties;
use crate::application::audit::property_search_event;
use crate::application::ports::PropertyDirectory;
use crate::application::repositories::traits::PropertySearchRepository;
use crate::enterprise::entities::PropertySearch;

pub struct SavePropertySearchRequest {
    pub contact_id: Uuid,
    pub search: PropertySearch,
    pub version: Option<i64>,
}

pub struct SavePropertySearchUseCase {
    property_search_repository: Arc<dyn PropertySearchRepository>,
    property_directory: Arc<dyn PropertyDirectory>,
}

impl SavePropertySearchUseCase {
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
        request: SavePropertySearchRequest,
    ) -> Result<(), UseCaseError> {
        actor.require("customer:write")?;
        require_properties(&*self.property_directory, actor)?;

        let contact_id = request.contact_id;
        let search = request.search.checked()?;
        let audit = |fields: &[&'static str]| property_search_event(actor, contact_id, fields);
        self.property_search_repository
            .save(
                actor.into(),
                actor.user_id(),
                contact_id,
                search,
                request.version,
                &audit,
            )
            .await
    }
}
