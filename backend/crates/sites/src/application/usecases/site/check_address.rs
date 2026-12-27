use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::door::PanelDoor;
use crate::application::repositories::traits::SiteRepository;
use crate::enterprise::value_objects::SiteAddress;

pub struct CheckAddressRequest {
    pub address: String,
}

pub struct CheckAddressResponse {
    pub is_available: bool,
}

pub struct CheckAddressUseCase {
    door: PanelDoor,
    sites: Arc<dyn SiteRepository>,
}

impl CheckAddressUseCase {
    pub fn new(door: PanelDoor, sites: Arc<dyn SiteRepository>) -> Self {
        Self { door, sites }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CheckAddressRequest,
    ) -> Result<CheckAddressResponse, UseCaseError> {
        self.door.open(actor).await?;
        let address = SiteAddress::parse(&request.address)?;
        let free = self
            .sites
            .available(actor.workspace_id(), std::slice::from_ref(&address))
            .await?;
        let is_available = !address.is_reserved() && !free.is_empty();
        Ok(CheckAddressResponse { is_available })
    }
}
