use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use uuid::Uuid;

use super::property_link::property_to_link;
use crate::application::audit::{contact_event, deal_event, lead_event};
use crate::application::ports::PropertyDirectory;
use crate::application::repositories::traits::{
    DealRepository, NewCard, PropertyCopied, StageRepository,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Contact, ContactData, Deal, DealData, DealParty, Lead, LeadData, Property, Utm,
};
use crate::enterprise::value_objects::{
    LeadIntent, LeadSource, Ownership, PartyRole, StageKind, WhatsApp,
};

pub enum CardCustomer {
    Registered(Uuid),
    New {
        name: String,
        whatsapp: String,
        ownership: Option<Ownership>,
    },
}

pub struct RegisterDealRequest {
    pub customer: CardCustomer,
    pub stage_id: Option<Uuid>,
    pub intent: LeadIntent,
    pub source: Option<LeadSource>,
    pub property_id: Option<Uuid>,
    pub property_title: Option<String>,
    pub value_cents: Option<i64>,
}

pub struct RegisterDealResponse {
    pub data: Deal,
}

pub struct RegisterDealUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
    properties: Arc<dyn PropertyDirectory>,
}

impl RegisterDealUseCase {
    pub fn new(
        stage_repository: Arc<dyn StageRepository>,
        deal_repository: Arc<dyn DealRepository>,
        properties: Arc<dyn PropertyDirectory>,
    ) -> Self {
        Self {
            stage_repository,
            deal_repository,
            properties,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterDealRequest,
    ) -> Result<RegisterDealResponse, UseCaseError> {
        actor.require("customer:write")?;

        let workspace_id = actor.workspace_id();
        let now = clock::now();
        let source = LeadSource::chosen_by_person(request.source)?;
        let (contact_id, contact, origin) = match request.customer {
            CardCustomer::Registered(id) => (id, None, None),
            CardCustomer::New {
                name,
                whatsapp,
                ownership,
            } => {
                let origin = Scope::from(actor).origin(ownership)?;
                let data = ContactData {
                    source,
                    ..ContactData::named(name, WhatsApp::parse(&whatsapp)?, now)
                };
                let contact = Contact::new(workspace_id, data, now)?;
                (contact.id(), Some(contact), origin)
            }
        };
        let stages = self.stage_repository.list(workspace_id).await?;
        let stage = stages
            .iter()
            .find(|stage| match request.stage_id {
                Some(id) => stage.id() == id && stage.kind().is_open(),
                None => stage.kind() == StageKind::New,
            })
            .ok_or_else(|| UseCaseError::validation("stage_id", "Escolha uma etapa aberta."))?;
        let linked = match request.property_id {
            Some(id) => Some(property_to_link(self.properties.as_ref(), actor, id).await?),
            None => None,
        };
        let role = match request.intent {
            LeadIntent::Buy => PartyRole::Buyer,
            LeadIntent::Sell => PartyRole::Seller,
        };
        let deal = Deal::new(
            workspace_id,
            DealData {
                stage_id: stage.id(),
                position: 0,
                value_cents: request.value_cents.or(linked
                    .as_ref()
                    .and_then(|property| property.sale_price_cents)),
                property: match linked.clone() {
                    Some(property) => Property {
                        id: Some(property.id),
                        title: request.property_title.or(Some(property.title)),
                        property_use: property.property_use,
                        property_type: Some(property.property_type),
                        ..Property::default()
                    },
                    None => Property {
                        title: request.property_title,
                        ..Property::default()
                    },
                },
                fee: None,
                contract_url: None,
                ending: None,
                description: None,
                due_on: None,
                assignees: vec![actor.user_id()],
                parties: vec![DealParty { contact_id, role }],
                external_reference: None,
            },
        )?;
        let lead = Lead::new(
            workspace_id,
            LeadData {
                contact_id,
                deal_id: deal.id(),
                intent: request.intent,
                source,
                campaign: None,
                utm: Utm::default(),
                property_of_interest: None,
                down_payment_cents: None,
                desired_installment_cents: None,
                message: None,
                received_at: now,
                external_reference: None,
            },
        )?;
        let mut events = Vec::new();
        if let Some(contact) = &contact {
            events.push(contact_event(actor, AuditAction::Created, None, contact)?);
        }
        events.push(deal_event(actor, AuditAction::Created, None, &deal)?);
        events.push(lead_event(actor, AuditAction::Created, None, &lead)?);
        let card = NewCard {
            contact,
            origin,
            deal,
            lead,
            property: linked.as_ref().map(PropertyCopied::from),
        };
        self.deal_repository
            .insert(actor.into(), &card, actor.user_id(), &events)
            .await?;

        Ok(RegisterDealResponse { data: card.deal })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryPropertyDirectory;
    use crate::application::repositories::fakes::{
        InMemoryDealRepository, InMemoryStageRepository,
    };
    use crate::test_support::actor;

    struct Setup {
        workspace_id: Uuid,
        stages: Arc<InMemoryStageRepository>,
        deals: Arc<InMemoryDealRepository>,
        use_case: RegisterDealUseCase,
    }

    fn setup() -> Setup {
        let stages = Arc::new(InMemoryStageRepository::default());
        let deals = Arc::new(InMemoryDealRepository::default());
        Setup {
            workspace_id: Uuid::now_v7(),
            use_case: RegisterDealUseCase::new(
                stages.clone(),
                deals.clone(),
                Arc::new(InMemoryPropertyDirectory::default()),
            ),
            stages,
            deals,
        }
    }

    fn quick() -> RegisterDealRequest {
        RegisterDealRequest {
            customer: CardCustomer::New {
                ownership: None,
                name: "Ana Inventada".into(),
                whatsapp: "62900000001".into(),
            },
            stage_id: None,
            intent: LeadIntent::Buy,
            source: None,
            property_id: None,
            property_title: None,
            value_cents: None,
        }
    }

    #[tokio::test]
    async fn a_name_and_a_whatsapp_create_contact_lead_and_deal_in_novo() {
        let setup = setup();
        let writer = actor(setup.workspace_id, &["customer:write"]);

        let deal = setup.use_case.handle(&writer, quick()).await.unwrap().data;

        let stages = setup.stages.list(setup.workspace_id).await.unwrap();
        let (contacts, leads) = (setup.deals.contacts(), setup.deals.leads());
        assert_eq!(deal.data().stage_id, stages[0].id());
        assert_eq!(deal.data().assignees, [writer.user_id()]);
        assert_eq!(deal.data().parties.len(), 1);
        assert_eq!(deal.data().parties[0].role, PartyRole::Buyer);
        assert_eq!(deal.data().parties[0].contact_id, contacts[0].id());
        assert_eq!(leads[0].data().deal_id, deal.id());
        assert_eq!(leads[0].data().contact_id, contacts[0].id());
        assert_eq!(leads[0].data().source, None);
        let entities: Vec<String> = setup
            .deals
            .events()
            .iter()
            .map(|event| event.payload["entity"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(entities, ["contact", "deal", "lead"]);
    }

    #[tokio::test]
    async fn a_registered_seller_enters_the_chosen_stage_without_a_new_contact() {
        let setup = setup();
        let writer = actor(setup.workspace_id, &["customer:write"]);
        let stage_id = setup.stages.list(setup.workspace_id).await.unwrap()[2].id();
        let contact_id = Uuid::now_v7();
        let request = RegisterDealRequest {
            customer: CardCustomer::Registered(contact_id),
            stage_id: Some(stage_id),
            intent: LeadIntent::Sell,
            source: Some(LeadSource::Ad),
            property_id: None,
            property_title: Some(" Casa Inventada ".into()),
            value_cents: Some(35_000_000),
        };

        let deal = setup.use_case.handle(&writer, request).await.unwrap().data;

        assert!(setup.deals.contacts().is_empty());
        assert_eq!(deal.data().stage_id, stage_id);
        assert_eq!(deal.data().parties[0].role, PartyRole::Seller);
        assert_eq!(deal.data().parties[0].contact_id, contact_id);
        assert_eq!(
            deal.data().property.title.as_deref(),
            Some("Casa Inventada")
        );
        assert_eq!(setup.deals.leads()[0].data().source, Some(LeadSource::Ad));
    }

    #[tokio::test]
    async fn invalid_data_and_closed_stages_are_422_and_store_nothing() {
        let setup = setup();
        let writer = actor(setup.workspace_id, &["customer:write"]);
        let stages = setup.stages.list(setup.workspace_id).await.unwrap();
        let foreign = setup.stages.list(Uuid::now_v7()).await.unwrap()[0].id();
        let with = |change: &dyn Fn(&mut RegisterDealRequest)| {
            let mut request = quick();
            change(&mut request);
            request
        };
        let person = |name: &str, whatsapp: &str| CardCustomer::New {
            ownership: None,
            name: name.into(),
            whatsapp: whatsapp.into(),
        };
        for (field, request) in [
            (
                "name",
                with(&|request| request.customer = person(" ", "62900000001")),
            ),
            (
                "whatsapp",
                with(&|request| request.customer = person("Ana", "123")),
            ),
            (
                "source",
                with(&|request| request.source = Some(LeadSource::Site)),
            ),
            (
                "stage_id",
                with(&|request| request.stage_id = Some(stages[5].id())),
            ),
            (
                "stage_id",
                with(&|request| request.stage_id = Some(stages[6].id())),
            ),
            (
                "stage_id",
                with(&|request| request.stage_id = Some(foreign)),
            ),
            (
                "value_cents",
                with(&|request| request.value_cents = Some(-1)),
            ),
        ] {
            let error = setup.use_case.handle(&writer, request).await.err().unwrap();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
        let reader = actor(setup.workspace_id, &["customer:read"]);
        let refused = setup.use_case.handle(&reader, quick()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        assert!(setup.deals.deals().is_empty() && setup.deals.events().is_empty());
    }
}
