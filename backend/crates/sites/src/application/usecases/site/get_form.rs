use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::door::PanelDoor;
use crate::application::ports::{FormSettings, SiteForm};

pub struct GetFormResponse {
    pub data: FormSettings,
}

pub struct GetFormUseCase {
    door: PanelDoor,
    forms: Arc<dyn SiteForm>,
}

impl GetFormUseCase {
    pub fn new(door: PanelDoor, forms: Arc<dyn SiteForm>) -> Self {
        Self { door, forms }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<GetFormResponse, UseCaseError> {
        self.door.open(actor).await?;
        let data = self.forms.settings(actor).await?;
        Ok(GetFormResponse { data })
    }
}
