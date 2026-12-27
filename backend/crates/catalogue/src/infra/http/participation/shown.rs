use super::{CatalogueParticipationDto, CatalogueParticipationResponse};
use crate::application::door::RULES_VERSION;
use crate::application::ports::Broker;
use crate::application::usecases::participation::Participation;
use crate::infra::http::people::{CatalogueBrokerDto, CatalogueCreciDto};

impl From<Participation> for CatalogueParticipationResponse {
    fn from(participation: Participation) -> Self {
        let participant = participation.participant;
        let version = participant.as_ref().map_or(0, |saved| saved.version);
        let accepted = participant.as_ref().map(|saved| saved.rules_version);
        Self {
            data: CatalogueParticipationDto {
                is_open: participation.is_open,
                is_blocked: participation.is_blocked,
                missing: participation.missing.into_iter().map(Into::into).collect(),
                partner_whatsapp: participant.map(|saved| saved.partner_whatsapp),
                rules_version: RULES_VERSION,
                accepted_rules_version: accepted,
                has_offers: participation.has_offers,
                version,
            },
        }
    }
}

impl From<&Broker> for CatalogueBrokerDto {
    fn from(broker: &Broker) -> Self {
        Self {
            professional_name: broker.professional_name.clone(),
            creci: CatalogueCreciDto {
                number: broker.creci.number().into(),
                state: broker.creci.state().into(),
                is_company: broker.is_company,
            },
        }
    }
}
