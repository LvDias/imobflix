use std::sync::Arc;

use serde_json::json;
use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use uuid::Uuid;

use super::property_link::{
    ONE_LINK, PLAN_WITHOUT_DEVELOPMENT, copy_of, development_to_link, no_link_in_a_rental,
    price_of, property_to_link, require_developments,
};
use crate::application::attempt::Attempt;
use crate::application::audit::{contact_event, deal_event, lead_event};
use crate::application::ports::PropertyDirectory;
use crate::application::repositories::traits::{
    DealAttempt, DealRepository, DevelopmentCopied, LinkCopied, NewCard, PropertyCopied,
    StageRepository,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Contact, ContactData, Deal, DealData, DealParty, Lead, LeadData, Property, Utm,
};
use crate::enterprise::value_objects::{
    FunnelKind, LeadIntent, LeadSource, Ownership, PartyRole, StageKind, WhatsApp,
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
    pub action_id: Option<Uuid>,
    pub customer: CardCustomer,
    pub stage_id: Option<Uuid>,
    pub intent: LeadIntent,
    pub source: Option<LeadSource>,
    pub property_id: Option<Uuid>,
    pub development_id: Option<Uuid>,
    pub floor_plan_id: Option<Uuid>,
    pub property_title: Option<String>,
    pub value_cents: Option<i64>,
}

impl RegisterDealRequest {
    /// Every field but the code, as it was sent.
    fn content(&self) -> String {
        let customer = match &self.customer {
            CardCustomer::Registered(id) => json!(id),
            CardCustomer::New {
                name,
                whatsapp,
                ownership,
            } => json!([name, whatsapp, ownership.map(Ownership::as_str)]),
        };
        json!([
            customer,
            self.stage_id,
            self.intent.as_str(),
            self.source.map(LeadSource::as_str),
            self.property_id,
            self.development_id,
            self.floor_plan_id,
            self.property_title,
            self.value_cents,
        ])
        .to_string()
    }
}

pub struct RegisterDealResponse {
    pub data: Deal,
}

pub struct RegisterDealUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
    properties: Arc<dyn PropertyDirectory>,
    rent_funnel_enabled: bool,
}

impl RegisterDealUseCase {
    pub fn new(
        stage_repository: Arc<dyn StageRepository>,
        deal_repository: Arc<dyn DealRepository>,
        properties: Arc<dyn PropertyDirectory>,
        rent_funnel_enabled: bool,
    ) -> Self {
        Self {
            stage_repository,
            deal_repository,
            properties,
            rent_funnel_enabled,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterDealRequest,
    ) -> Result<RegisterDealResponse, UseCaseError> {
        actor.require("customer:write")?;

        let attempt = request.action_id.map(|id| DealAttempt {
            attempt: Attempt::new(actor, id),
            content: request.content(),
        });
        // Before the content is checked: the stage or the property may have left meanwhile.
        if let Some(attempt) = &attempt {
            let first = self.deal_repository.registered_by(actor.into(), attempt);
            if let Some(data) = first.await? {
                return Ok(RegisterDealResponse { data });
            }
        }
        let workspace_id = actor.workspace_id();
        let now = clock::now();
        let link = [
            request.property_id,
            request.development_id,
            request.floor_plan_id,
        ];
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
                None => stage.funnel() == FunnelKind::Sale && stage.kind() == StageKind::New,
            })
            .ok_or_else(|| UseCaseError::validation("stage_id", "Escolha uma etapa aberta."))?;
        if stage.funnel() == FunnelKind::Rent {
            // The stages are still listed while a rental deal is left.
            if !self.rent_funnel_enabled {
                return Err(UseCaseError::validation(
                    "stage_id",
                    "O funil de aluguel não recebe negócios novos.",
                ));
            }
            if link.iter().any(Option::is_some) {
                return Err(no_link_in_a_rental());
            }
        }
        let (copied, price_cents, linked) = self.linked(actor, link).await?;
        let role = match request.intent {
            LeadIntent::Buy => PartyRole::Buyer,
            LeadIntent::Sell => PartyRole::Seller,
        };
        let deal = Deal::new(
            workspace_id,
            DealData {
                stage_id: stage.id(),
                position: 0,
                value_cents: request.value_cents.or(price_cents),
                property: Property {
                    title: request.property_title.or(copied.title),
                    ..copied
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
            linked,
        };
        let first = self
            .deal_repository
            .insert(
                actor.into(),
                &card,
                actor.user_id(),
                attempt.as_ref(),
                &events,
            )
            .await?;

        Ok(RegisterDealResponse {
            data: first.unwrap_or(card.deal),
        })
    }

    /// What the deal copies, with the price, and what has to stay the same until it is stored.
    async fn linked(
        &self,
        actor: &Actor,
        [property_id, development_id, floor_plan_id]: [Option<Uuid>; 3],
    ) -> Result<(Property, Option<i64>, Option<LinkCopied>), UseCaseError> {
        let properties = self.properties.as_ref();
        let refuse = |field, message| Err(UseCaseError::validation(field, message));
        match (property_id, development_id, floor_plan_id) {
            (None, None, None) => Ok((Property::default(), None, None)),
            (Some(id), None, None) => {
                let property = property_to_link(properties, actor, id).await?;
                let linked = LinkCopied::Property(PropertyCopied::from(&property));
                let copied = Property {
                    id: Some(property.id),
                    title: Some(property.title),
                    property_use: property.property_use,
                    property_type: Some(property.property_type),
                    ..Property::default()
                };
                Ok((copied, property.sale_price_cents, Some(linked)))
            }
            (property_id, Some(id), floor_plan_id) => {
                require_developments(properties, actor, "development_id")?;
                if property_id.is_some() {
                    return refuse("development_id", ONE_LINK);
                }
                let found = development_to_link(properties, actor, id, floor_plan_id).await?;
                let linked = LinkCopied::Development(DevelopmentCopied::from(&found));
                Ok((copy_of(&found, None), price_of(&found), Some(linked)))
            }
            (_, None, Some(_)) => {
                require_developments(properties, actor, "floor_plan_id")?;
                refuse("floor_plan_id", PLAN_WITHOUT_DEVELOPMENT)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryPropertyDirectory;
    use crate::application::ports::{ListedPrice, RegisteredDevelopment, RegisteredFloorPlan};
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
                true,
            ),
            stages,
            deals,
        }
    }

    fn quick() -> RegisterDealRequest {
        RegisterDealRequest {
            action_id: None,
            customer: CardCustomer::New {
                ownership: None,
                name: "Ana Inventada".into(),
                whatsapp: "62900000001".into(),
            },
            stage_id: None,
            intent: LeadIntent::Buy,
            source: None,
            property_id: None,
            development_id: None,
            floor_plan_id: None,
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
    async fn any_field_that_changes_makes_another_content() {
        let id = Uuid::now_v7();
        let person = |name: &str, whatsapp: &str, ownership| CardCustomer::New {
            name: name.into(),
            whatsapp: whatsapp.into(),
            ownership,
        };
        let changes: [&dyn Fn(&mut RegisterDealRequest); 12] = [
            &|_| {},
            &|request| request.customer = CardCustomer::Registered(id),
            &|request| request.customer = person("Bia Inventada", "62900000001", None),
            &|request| request.customer = person("Ana Inventada", "62900000002", None),
            &|request| {
                let ownership = Some(Ownership::Broker);
                request.customer = person("Ana Inventada", "62900000001", ownership);
            },
            &|request| request.stage_id = Some(id),
            &|request| request.intent = LeadIntent::Sell,
            &|request| request.source = Some(LeadSource::Ad),
            &|request| request.property_id = Some(id),
            &|request| request.development_id = Some(id),
            &|request| request.floor_plan_id = Some(id),
            &|request| request.property_title = Some("Casa".into()),
        ];
        let mut contents: Vec<String> = changes
            .iter()
            .map(|change| {
                let mut request = quick();
                change(&mut request);
                request.content()
            })
            .collect();
        let valued = RegisterDealRequest {
            value_cents: Some(1),
            ..quick()
        };
        contents.push(valued.content());
        let count = contents.len();
        contents.sort();
        contents.dedup();
        assert_eq!(contents.len(), count);

        let sent_again = RegisterDealRequest {
            action_id: Some(id),
            ..quick()
        };
        assert_eq!(sent_again.content(), quick().content());
    }

    #[tokio::test]
    async fn a_registered_seller_enters_the_chosen_stage_without_a_new_contact() {
        let setup = setup();
        let writer = actor(setup.workspace_id, &["customer:write"]);
        let stage_id = setup.stages.list(setup.workspace_id).await.unwrap()[2].id();
        let contact_id = Uuid::now_v7();
        let request = RegisterDealRequest {
            action_id: None,
            customer: CardCustomer::Registered(contact_id),
            stage_id: Some(stage_id),
            intent: LeadIntent::Sell,
            source: Some(LeadSource::Ad),
            property_id: None,
            development_id: None,
            floor_plan_id: None,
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
    async fn a_rental_enters_only_with_the_switch_on_and_without_a_registered_property() {
        let workspace_id = Uuid::now_v7();
        let writer = actor(workspace_id, &["customer:write", "property:read"]);
        let stages = Arc::new(InMemoryStageRepository::with_rent());
        let list = stages.list(workspace_id).await.unwrap();
        let deals = Arc::new(InMemoryDealRepository::default());
        let use_case = |is_on| {
            RegisterDealUseCase::new(
                stages.clone(),
                deals.clone(),
                Arc::new(InMemoryPropertyDirectory::default()),
                is_on,
            )
        };
        let in_rent = || RegisterDealRequest {
            stage_id: Some(list[7].id()),
            ..quick()
        };
        let linked = RegisterDealRequest {
            property_id: Some(Uuid::now_v7()),
            ..in_rent()
        };
        for (is_on, request, field) in [
            (false, in_rent(), "stage_id"),
            (true, linked, "property_id"),
        ] {
            let error = use_case(is_on)
                .handle(&writer, request)
                .await
                .err()
                .unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
        assert!(deals.deals().is_empty());

        let deal = use_case(true).handle(&writer, in_rent()).await;
        assert_eq!(deal.unwrap().data.data().stage_id, list[7].id());
        let sale = use_case(true).handle(&writer, quick()).await;
        assert_eq!(sale.unwrap().data.data().stage_id, list[0].id());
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

    #[tokio::test]
    async fn a_development_is_copied_and_never_with_a_property() {
        let workspace_id = Uuid::now_v7();
        let plan = RegisteredFloorPlan {
            id: Uuid::now_v7(),
            version: 1,
            is_removed: false,
            name: "2 quartos".into(),
            property_use: None,
            property_type: "Lote".into(),
            price: Some(ListedPrice {
                price_cents: 59_600_000,
                is_in_force: true,
                ends_on: None,
            }),
        };
        let tower = RegisteredDevelopment {
            id: Uuid::now_v7(),
            version: 1,
            catalog_version: 1,
            is_removed: false,
            name: "Torre Inventada".into(),
            developer_name: "Construtora Exemplo".into(),
            property_use: None,
            property_type: "Apartamento".into(),
            floor_plan: None,
        };
        let directory = InMemoryPropertyDirectory::default().with_development(
            workspace_id,
            tower.clone(),
            vec![plan.clone()],
        );
        let deals = Arc::new(InMemoryDealRepository::default());
        let use_case = RegisterDealUseCase::new(
            Arc::new(InMemoryStageRepository::default()),
            deals.clone(),
            Arc::new(directory),
            false,
        );
        let writer = actor(workspace_id, &["customer:write", "property:read"]);
        let with = |property_id, development_id, floor_plan_id| RegisterDealRequest {
            property_id,
            development_id,
            floor_plan_id,
            ..quick()
        };

        for (request, field) in [
            (
                with(Some(Uuid::now_v7()), Some(tower.id), None),
                "development_id",
            ),
            (with(None, None, Some(plan.id)), "floor_plan_id"),
            (
                with(None, Some(tower.id), Some(Uuid::now_v7())),
                "floor_plan_id",
            ),
        ] {
            let error = use_case.handle(&writer, request).await.err().unwrap();
            assert_eq!(error.body().error.field.as_deref(), Some(field));
        }
        let blind = actor(workspace_id, &["customer:write"]);
        let refused = use_case.handle(&blind, with(None, Some(tower.id), None));
        assert!(matches!(refused.await, Err(UseCaseError::Forbidden)));
        assert!(deals.deals().is_empty());

        let request = RegisterDealRequest {
            property_title: Some("Título escrito".into()),
            ..with(None, Some(tower.id), Some(plan.id))
        };
        let deal = use_case.handle(&writer, request).await.unwrap().data;
        let property = &deal.data().property;
        assert_eq!(property.title.as_deref(), Some("Título escrito"));
        assert_eq!(property.floor_plan.as_deref(), Some("2 quartos"));
        assert_eq!(property.property_type.as_deref(), Some("Lote"));
        assert_eq!(deal.data().value_cents, Some(59_600_000));
    }
}
