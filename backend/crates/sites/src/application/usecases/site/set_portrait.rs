use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::door::{OwnSite, PanelDoor};
use crate::application::my_site::{MySite, MySiteDesk};
use crate::application::portraits::{PortraitFiles, files_of};
use crate::application::ports::{Broker, BrokerDirectory};
use crate::enterprise::entities::{Portrait, Site};

pub struct SetPortraitRequest {
    pub version: i64,
    pub is_used: bool,
}

pub struct SetPortraitResponse {
    pub data: MySite,
}

pub struct SetPortraitUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
    brokers: Arc<dyn BrokerDirectory>,
    files: PortraitFiles,
}

impl SetPortraitUseCase {
    pub fn new(
        door: PanelDoor,
        desk: MySiteDesk,
        brokers: Arc<dyn BrokerDirectory>,
        files: PortraitFiles,
    ) -> Self {
        Self {
            door,
            desk,
            brokers,
            files,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetPortraitRequest,
    ) -> Result<SetPortraitResponse, UseCaseError> {
        let OwnSite { site, broker } = self.door.open(actor).await?;
        site.require_version(request.version)?;
        let workspace_id = site.workspace_id;
        // Before the new copies: nothing that another request makes after this one is in the list.
        let old = self.files.list(workspace_id).await?;
        let portrait = match request.is_used {
            true => Some(self.copy(&site, &broker).await?),
            false => None,
        };
        let new = portrait.as_ref().map(files_of).unwrap_or_default();
        let after = Site {
            portrait,
            ..site.clone()
        };
        let site = match self.desk.save(actor, site, after).await {
            Ok(site) => site,
            Err(error) => {
                self.files.forget(workspace_id, new).await;
                return Err(error);
            }
        };
        self.files.forget(workspace_id, old).await;
        let data = self.desk.show(actor, OwnSite { site, broker }).await?;
        Ok(SetPortraitResponse { data })
    }

    /// The key was read before the bytes: with another photo sent in between, the page offers the new one again.
    async fn copy(&self, site: &Site, broker: &Broker) -> Result<Portrait, UseCaseError> {
        let no_photo = || UseCaseError::validation("is_used", "Falta a foto no seu perfil.");
        let source = broker.photo_key.clone().ok_or_else(no_photo)?;
        let photo = self.brokers.photo(site.workspace_id).await?;
        let photo = photo.ok_or_else(no_photo)?;
        self.files.make(site.workspace_id, source, photo).await
    }
}
