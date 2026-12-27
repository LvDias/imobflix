use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};

use crate::application::audit::site_changed;
use crate::application::door::{OwnSite, PanelDoor};
use crate::application::my_site::{MySite, MySiteDesk};
use crate::application::repositories::traits::SiteRepository;
use crate::enterprise::value_objects::SiteAddress;

const NOT_AVAILABLE: &str = "Este endereço não está disponível. Tente outro.";

pub struct ChangeAddressRequest {
    pub version: i64,
    pub address: String,
}

pub struct ChangeAddressResponse {
    pub data: MySite,
}

pub struct ChangeAddressUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
    sites: Arc<dyn SiteRepository>,
}

impl ChangeAddressUseCase {
    pub fn new(door: PanelDoor, desk: MySiteDesk, sites: Arc<dyn SiteRepository>) -> Self {
        Self { door, desk, sites }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeAddressRequest,
    ) -> Result<ChangeAddressResponse, UseCaseError> {
        let OwnSite { mut site, broker } = self.door.open(actor).await?;
        site.require_version(request.version)?;
        let address = SiteAddress::parse(&request.address)?;
        if address.is_reserved() {
            return Err(UseCaseError::Refused(NOT_AVAILABLE.into()));
        }
        let now = clock::now();
        let after = site.clone().moved_to(address, now)?;
        if after.address != site.address
            && let Some(event) = site_changed(actor, &site, &after)?
        {
            let after = after.next_version(now);
            if !self.sites.save_address(&after, &event).await? {
                return Err(UseCaseError::Refused(NOT_AVAILABLE.into()));
            }
            site = after;
        }
        let data = self.desk.show(actor, OwnSite { site, broker }).await?;
        Ok(ChangeAddressResponse { data })
    }
}
