use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};

use crate::application::door::{OwnSite, PanelDoor};
use crate::application::my_site::{MySite, MySiteDesk};
use crate::application::ports::{Broker, MissingItem, SiteForm};
use crate::enterprise::entities::Site;
use crate::enterprise::value_objects::unfinished;

pub struct SetStateRequest {
    pub version: i64,
    pub is_on: bool,
}

pub struct SetStateResponse {
    pub data: MySite,
}

pub struct SetStateUseCase {
    door: PanelDoor,
    desk: MySiteDesk,
    forms: Arc<dyn SiteForm>,
}

impl SetStateUseCase {
    pub fn new(door: PanelDoor, desk: MySiteDesk, forms: Arc<dyn SiteForm>) -> Self {
        Self { door, desk, forms }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetStateRequest,
    ) -> Result<SetStateResponse, UseCaseError> {
        let OwnSite { site, broker } = self.door.open(actor).await?;
        site.require_version(request.version)?;
        if request.is_on && !site.is_on {
            self.require_everything(actor, &site, &broker).await?;
        }
        let after = site.clone().turned(request.is_on, clock::now());
        let site = match site.is_on == request.is_on {
            true => site,
            false => self.desk.save(actor, site, after).await?,
        };
        let data = self.desk.show(actor, OwnSite { site, broker }).await?;
        Ok(SetStateResponse { data })
    }

    async fn require_everything(
        &self,
        actor: &Actor,
        site: &Site,
        broker: &Broker,
    ) -> Result<(), UseCaseError> {
        let form = self.forms.settings(actor).await?;
        let mut missing = Vec::new();
        if site.address.is_none() {
            missing.push("endereço do site");
        }
        if form.version == 0 {
            missing.push("texto da autorização do formulário");
        }
        if site.whatsapp.is_none() && !form.is_active {
            missing.push("WhatsApp ou formulário ligado");
        }
        let of_profile = broker.missing.iter().map(|item| name_of(*item));
        missing.extend(of_profile);
        for (is_there, item) in [
            (
                broker.professional_name.is_some(),
                MissingItem::ProfessionalName,
            ),
            (broker.creci.is_some(), MissingItem::Creci),
        ] {
            if !is_there && !broker.missing.contains(&item) {
                missing.push(name_of(item));
            }
        }
        let mut missing: Vec<String> = missing.into_iter().map(String::from).collect();
        for (name, text) in [
            ("texto da autorização do formulário", &form.consent_text),
            ("frase do site", &site.headline),
            ("nome profissional no perfil", &broker.professional_name),
            ("apresentação no perfil", &broker.presentation),
        ] {
            if let Some(part) = text.as_deref().and_then(unfinished) {
                missing.push(format!("{name}, que ainda tem {part}"));
            }
        }
        if missing.is_empty() {
            return Ok(());
        }
        let missing = missing.join(", ");
        Err(UseCaseError::Refused(format!(
            "Falta para ligar o site: {missing}."
        )))
    }
}

fn name_of(item: MissingItem) -> &'static str {
    match item {
        MissingItem::ProfessionalName => "nome profissional no perfil",
        MissingItem::Document => "documento no perfil",
        MissingItem::Creci => "CRECI no perfil",
        MissingItem::Photo => "foto no perfil",
        MissingItem::Address => "endereço no perfil",
        MissingItem::ServiceArea => "área de atuação no perfil",
        MissingItem::CreciCheck => "conferência do CRECI pela nossa equipe",
    }
}
