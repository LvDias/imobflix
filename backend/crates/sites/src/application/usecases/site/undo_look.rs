use shared_kernel::{Actor, UseCaseError};

use crate::application::audit::LookStep;
use crate::application::door::{OwnSite, PanelDoor};
use crate::application::my_site::{MySite, MySiteDesk};

pub struct UndoLookRequest {
    pub version: i64,
}

pub struct UndoLookResponse {
    pub data: MySite,
}

pub struct UndoLookUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
}

impl UndoLookUseCase {
    pub fn new(door: PanelDoor, desk: MySiteDesk) -> Self {
        Self { door, desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoLookRequest,
    ) -> Result<UndoLookResponse, UseCaseError> {
        let OwnSite { site, broker } = self.door.open(actor).await?;
        site.require_version(request.version)?;
        let after = site.clone().with_look_undone();
        let after = after.ok_or_else(|| {
            UseCaseError::Refused("Não há um modelo anterior para voltar.".into())
        })?;
        let saved = self.desk.save_look(actor, site, after, LookStep::Undone);
        let site = saved.await?;
        let data = self.desk.show(actor, OwnSite { site, broker }).await?;
        Ok(UndoLookResponse { data })
    }
}
