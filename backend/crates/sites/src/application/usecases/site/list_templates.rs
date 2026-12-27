use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::door::PanelDoor;
use crate::application::repositories::traits::{TemplateRepository, UnreadableTemplate};
use crate::enterprise::entities::Template;
use crate::enterprise::value_objects::ReadyLook;

pub struct ListTemplatesResponse {
    pub ready: [ReadyLook; 4],
    pub own: Vec<Template>,
    pub unreadable: Vec<UnreadableTemplate>,
}

pub struct ListTemplatesUseCase {
    door: PanelDoor,
    templates: Arc<dyn TemplateRepository>,
}

impl ListTemplatesUseCase {
    pub fn new(door: PanelDoor, templates: Arc<dyn TemplateRepository>) -> Self {
        Self { door, templates }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListTemplatesResponse, UseCaseError> {
        self.door.open(actor).await?;
        Ok(ListTemplatesResponse {
            ready: ReadyLook::ALL,
            own: self.templates.list(actor.workspace_id()).await?,
            unreadable: self.templates.unreadable(actor.workspace_id()).await?,
        })
    }
}
