use shared_kernel::{Actor, UseCaseError};

use crate::application::door::PanelDoor;
use crate::enterprise::value_objects::{Look, ReadyLook};

pub struct ListTemplatesResponse {
    pub ready: Vec<Look>,
}

pub struct ListTemplatesUseCase {
    door: PanelDoor,
}

impl ListTemplatesUseCase {
    pub fn new(door: PanelDoor) -> Self {
        Self { door }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListTemplatesResponse, UseCaseError> {
        self.door.open(actor).await?;
        let ready = ReadyLook::ALL.map(ReadyLook::look).to_vec();
        Ok(ListTemplatesResponse { ready })
    }
}
