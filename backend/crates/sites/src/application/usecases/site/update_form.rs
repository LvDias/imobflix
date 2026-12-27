use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::NO_CONTACT;
use crate::application::door::PanelDoor;
use crate::application::ports::{FormSettings, SaveFormSettings, SiteForm};
use crate::enterprise::value_objects::require_finished;

pub struct UpdateFormRequest {
    pub settings: SaveFormSettings,
}

pub struct UpdateFormResponse {
    pub data: FormSettings,
}

pub struct UpdateFormUseCase {
    door: PanelDoor,
    forms: Arc<dyn SiteForm>,
}

impl UpdateFormUseCase {
    pub fn new(door: PanelDoor, forms: Arc<dyn SiteForm>) -> Self {
        Self { door, forms }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateFormRequest,
    ) -> Result<UpdateFormResponse, UseCaseError> {
        let site = self.door.open(actor).await?.site;
        if !request.settings.is_active && site.is_on && site.whatsapp.is_none() {
            return Err(UseCaseError::validation("is_active", NO_CONTACT));
        }
        if site.is_on {
            require_finished("consent_text", Some(&request.settings.consent_text))?;
        }
        let data = self.forms.save(actor, request.settings).await?;
        Ok(UpdateFormResponse { data })
    }
}
