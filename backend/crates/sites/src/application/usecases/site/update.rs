use shared_kernel::{Actor, UseCaseError};

use super::NO_CONTACT;
use crate::application::door::{OwnSite, PanelDoor};
use crate::application::my_site::{MySite, MySiteDesk};
use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::{Accent, WhatsApp, require_finished, text};

pub struct UpdateSiteRequest {
    pub version: i64,
    pub headline: Option<String>,
    pub accent: Accent,
    pub whatsapp: Option<String>,
}

pub struct UpdateSiteResponse {
    pub data: MySite,
}

pub struct UpdateSiteUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
}

impl UpdateSiteUseCase {
    pub fn new(door: PanelDoor, desk: MySiteDesk) -> Self {
        Self { door, desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSiteRequest,
    ) -> Result<UpdateSiteResponse, UseCaseError> {
        let OwnSite { site, broker } = self.door.open(actor).await?;
        site.require_version(request.version)?;
        let whatsapp = request.whatsapp.filter(|typed| !typed.trim().is_empty());
        let after = Site {
            headline: text::headline(request.headline)?,
            accent: request.accent,
            whatsapp: whatsapp.as_deref().map(WhatsApp::parse).transpose()?,
            ..site.clone()
        };
        if after.is_on {
            require_finished("headline", after.headline.as_deref())?;
        }
        if after.is_on && after.whatsapp.is_none() && !self.desk.has_active_form(&after).await? {
            return Err(UseCaseError::validation("whatsapp", NO_CONTACT));
        }
        let site = self.desk.save(actor, site, after).await?;
        let data = self.desk.show(actor, OwnSite { site, broker }).await?;
        Ok(UpdateSiteResponse { data })
    }
}
