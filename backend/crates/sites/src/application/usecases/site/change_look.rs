use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::LookStep;
use crate::application::door::{OwnSite, PanelDoor};
use crate::application::my_site::{MySite, MySiteDesk};
use crate::application::repositories::traits::TemplateRepository;
use crate::application::usecases::template::own_template;
use crate::enterprise::value_objects::ReadyLook;

#[derive(Debug, Clone, Copy)]
pub enum ChosenTemplate {
    Ready(ReadyLook),
    Own(Uuid),
}

pub struct ChangeLookRequest {
    pub version: i64,
    pub template: ChosenTemplate,
}

pub struct ChangeLookResponse {
    pub data: MySite,
}

pub struct ChangeLookUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
    templates: Arc<dyn TemplateRepository>,
}

impl ChangeLookUseCase {
    pub fn new(door: PanelDoor, desk: MySiteDesk, templates: Arc<dyn TemplateRepository>) -> Self {
        Self {
            door,
            desk,
            templates,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeLookRequest,
    ) -> Result<ChangeLookResponse, UseCaseError> {
        let OwnSite { site, broker } = self.door.open(actor).await?;
        site.require_version(request.version)?;
        let after = match request.template {
            ChosenTemplate::Ready(ready) => site.clone().with_look(ready.look()),
            ChosenTemplate::Own(id) => {
                let template = own_template(self.templates.as_ref(), actor, id).await?;
                site.clone().with_template(&template)
            }
        };
        let saved = self.desk.save_look(actor, site, after, LookStep::Used);
        let site = saved.await?;
        let data = self.desk.show(actor, OwnSite { site, broker }).await?;
        Ok(ChangeLookResponse { data })
    }
}
