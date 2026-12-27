use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::audit::{ReadPart, site_read};
use crate::application::door::PanelDoor;
use crate::application::my_site::{MySite, MySiteDesk};
use crate::application::repositories::traits::SiteRepository;

pub struct GetSiteResponse {
    pub data: MySite,
}

pub struct GetSiteUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
    sites: Arc<dyn SiteRepository>,
}

impl GetSiteUseCase {
    pub fn new(door: PanelDoor, desk: MySiteDesk, sites: Arc<dyn SiteRepository>) -> Self {
        Self { door, desk, sites }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<GetSiteResponse, UseCaseError> {
        let own = self.door.open(actor).await?;
        // Here and not where it is read, or each visit to the site would write it.
        if own.site.is_look_unreadable || own.site.is_previous_look_unreadable {
            tracing::warn!(
                site_id = %own.site.id,
                is_look = own.site.is_look_unreadable,
                is_previous_look = own.site.is_previous_look_unreadable,
                "a stored look of a site cannot be read"
            );
        }
        if own.site.version > 0 {
            let event = site_read(actor, &own.site, ReadPart::MySite)?;
            self.sites.record(&event).await?;
        }
        let data = self.desk.show(actor, own).await?;
        Ok(GetSiteResponse { data })
    }
}
