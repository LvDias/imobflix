use shared_kernel::{Actor, UseCaseError};

use crate::application::audit::LookStep;
use crate::application::door::{OwnSite, PanelDoor};
use crate::application::my_site::{MySite, MySiteDesk};
use crate::enterprise::value_objects::ReadyLook;

pub struct ChangeLookRequest {
    pub version: i64,
    pub ready: ReadyLook,
}

pub struct ChangeLookResponse {
    pub data: MySite,
}

pub struct ChangeLookUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
}

impl ChangeLookUseCase {
    pub fn new(door: PanelDoor, desk: MySiteDesk) -> Self {
        Self { door, desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeLookRequest,
    ) -> Result<ChangeLookResponse, UseCaseError> {
        let OwnSite { site, broker } = self.door.open(actor).await?;
        site.require_version(request.version)?;
        let after = site.clone().with_look(request.ready.look());
        let saved = self.desk.save_look(actor, site, after, LookStep::Used);
        let site = saved.await?;
        let data = self.desk.show(actor, OwnSite { site, broker }).await?;
        Ok(ChangeLookResponse { data })
    }
}
