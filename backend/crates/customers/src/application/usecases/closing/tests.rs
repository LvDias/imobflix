use std::sync::Arc;

use serde_json::json;
use shared_kernel::{Actor, DocumentType, OutboxEvent, UseCaseError, clock};
use time::{Date, Duration};
use uuid::Uuid;

use super::close::{CloseDealRequest, CloseDealUseCase, ClosingAttempt};
use super::lose::{LoseDealRequest, LoseDealUseCase};
use super::reopen::{ReopenDealRequest, ReopenDealUseCase};
use crate::application::ports::fakes::InMemoryMemberDirectory;
use crate::application::queries::fakes::{InMemoryDealQuery, card};
use crate::application::queries::{DealCard, DealDetail, PartyDetail};
use crate::application::repositories::fakes::{InMemoryDealRepository, InMemoryStageRepository};
use crate::application::repositories::traits::{HoldTakes, StageRepository};
use crate::enterprise::entities::{
    Address, Closing, Deal, DealData, DealEnding, DealParty, HistoryChange, PartyIdentity,
    Property, Stage,
};
use crate::enterprise::value_objects::{
    ContactType, Fee, FeePercentage, FunnelKind, LossReason, MissingDealField, MissingPartyField,
    PartyRole, Placement, StageKind, WhatsApp,
};
use crate::test_support::{actor, buyer, deal_with};

const CLOSER: &[&str] = &["customer:write", "deal:close"];
const ASSISTANT: &[&str] = &["customer:read", "customer:write"];

fn today() -> Date {
    clock::business_date(clock::now())
}

fn complete() -> PartyIdentity {
    let text = |value: &str| Some(value.to_string());
    PartyIdentity {
        contact_type: ContactType::Person,
        document_type: Some(DocumentType::Cpf),
        has_rg: true,
        address: Address {
            zip_code: text("74000000"),
            street: text("Rua das Flores"),
            number: text("10"),
            complement: None,
            district: text("Centro"),
            city: text("Goiânia"),
            state: text("GO"),
        },
    }
}

fn incomplete() -> PartyIdentity {
    PartyIdentity {
        has_rg: false,
        address: Address::default(),
        document_type: None,
        ..complete()
    }
}

struct Scene {
    deal: Deal,
    parties: Vec<PartyDetail>,
    stages: Arc<InMemoryStageRepository>,
    list: Vec<Stage>,
}

impl Scene {
    async fn new(ending: Option<DealEnding>, people: &[(PartyRole, PartyIdentity)]) -> Self {
        Self::of(FunnelKind::Sale, ending, people).await
    }

    async fn of(
        funnel: FunnelKind,
        ending: Option<DealEnding>,
        people: &[(PartyRole, PartyIdentity)],
    ) -> Self {
        let workspace_id = Uuid::now_v7();
        let stages = Arc::new(InMemoryStageRepository::with_rent());
        let mut list = stages.list(workspace_id).await.unwrap();
        list.retain(|stage| stage.funnel() == funnel);
        let parties: Vec<PartyDetail> = people
            .iter()
            .map(|(role, identity)| PartyDetail {
                has_full_access: true,
                party: DealParty {
                    contact_id: Uuid::now_v7(),
                    role: *role,
                },
                name: "Ana Inventada".into(),
                whatsapp: WhatsApp::parse("62900000001").ok(),
                left_on: None,
                version: 4,
                first_contact_on: today() - Duration::days(84),
                identity: identity.clone(),
            })
            .collect();
        let stage = match ending {
            None => 3,
            Some(DealEnding::Closed(_)) => list.len() - 2,
            Some(DealEnding::Lost(_)) => list.len() - 1,
        };
        let data = DealData {
            ending,
            ..deal_with(
                workspace_id,
                list[stage].id(),
                parties.iter().map(|detail| detail.party).collect(),
            )
            .data()
            .clone()
        };
        Self {
            deal: Deal::new(workspace_id, data).unwrap(),
            parties,
            stages,
            list,
        }
    }

    fn deals(&self) -> Arc<InMemoryDealRepository> {
        Arc::new(InMemoryDealRepository::default().with(self.deal.clone()))
    }

    fn who(&self, permissions: &[&str]) -> Actor {
        actor(self.deal.workspace_id(), permissions)
    }

    fn close(&self, deals: Arc<InMemoryDealRepository>) -> CloseDealUseCase {
        let detail = DealDetail {
            deal: self.deal.clone(),
            card: DealCard {
                funnel: self.list[0].funnel(),
                ..card(StageKind::Open, clock::now())
            },
            parties: self.parties.clone(),
            leads: Vec::new(),
            created_at: clock::now(),
            erasure_request_ids: Vec::new(),
            hold: None,
        };
        let query = InMemoryDealQuery::default().with_detail(detail);
        CloseDealUseCase::new(
            self.stages.clone(),
            deals,
            Arc::new(query),
            Arc::new(InMemoryMemberDirectory::default()),
        )
    }

    fn agreed(&self) -> CloseDealRequest {
        CloseDealRequest {
            id: self.deal.id(),
            version: 1,
            property_title: Some("Casa Inventada".into()),
            sale_value_cents: Some(35_000_000),
            fee: Some(Fee::Percentage(FeePercentage::parse("2.6").unwrap())),
            closed_on: Some(today()),
            erasure_request_ids: Vec::new(),
            confirmed: HoldTakes::default(),
        }
    }
}

fn closed(on: Date) -> Option<DealEnding> {
    Some(DealEnding::Closed(Closing {
        id: Uuid::now_v7(),
        closed_on: on,
    }))
}

fn events_of(events: &[OutboxEvent], event_type: &str) -> Vec<OutboxEvent> {
    events
        .iter()
        .filter(|event| event.event_type == event_type)
        .cloned()
        .collect()
}

#[tokio::test]
async fn closing_publishes_what_was_agreed_and_keeps_the_fee_out_of_history_and_audit() {
    let people = [
        (PartyRole::Buyer, complete()),
        (PartyRole::CoBuyer, complete()),
        (PartyRole::Seller, incomplete()),
    ];
    let scene = Scene::new(None, &people).await;
    let deals = scene.deals();
    let closer = scene.who(CLOSER);

    let response = scene
        .close(deals.clone())
        .handle(&closer, scene.agreed())
        .await
        .unwrap();
    let ClosingAttempt::Closed(deal) = response.data else {
        panic!("incomplete");
    };

    assert_eq!(deal.version(), 2);
    assert_eq!(deal.data().stage_id, scene.list[5].id());
    assert_eq!(deals.placements(), [Placement::First]);
    let closing = deal.closing().unwrap();
    assert_eq!(closing.closed_on, today());
    assert_eq!(
        deals.outcomes(),
        [HistoryChange::DealClosed {
            sale_value_cents: Some(35_000_000)
        }]
    );
    let events = deals.events();
    assert_eq!(events.len(), 2);
    let published = &events_of(&events, "deal.closed")[0];
    assert_eq!(published.workspace_id, scene.deal.workspace_id());
    let parties = &scene.parties;
    assert_eq!(
        published.payload,
        json!({
            "deal_id": deal.id(),
            "closing_id": closing.id,
            "closed_on": today().to_string(),
            "sale_value_cents": 35_000_000,
            "fee_cents": 910_000,
            "fee_percentage": "2.6000",
            "parties": [
                { "contact_id": parties[0].party.contact_id, "role": "buyer" },
                { "contact_id": parties[1].party.contact_id, "role": "co_buyer" },
                { "contact_id": parties[2].party.contact_id, "role": "seller" },
            ],
        })
    );
    let audit = &events_of(&events, "audit.recorded")[0].payload["changes"];
    assert_eq!(audit["fee"], json!({ "changed": true }));
    assert_eq!(audit["closed_on"], json!(today().to_string()));
    let audit = audit.to_string();
    for fee in [":910000", "\"910000", "2.6"] {
        assert!(!audit.contains(fee), "{fee}: {audit}");
    }
}

#[tokio::test]
async fn everything_missing_comes_at_once_and_the_deal_stays() {
    let people = [
        (PartyRole::CoBuyer, incomplete()),
        (PartyRole::Seller, incomplete()),
    ];
    let scene = Scene::new(None, &people).await;
    let deals = scene.deals();
    let request = CloseDealRequest {
        property_title: Some("  ".into()),
        sale_value_cents: Some(0),
        fee: None,
        closed_on: None,
        ..scene.agreed()
    };
    let response = scene
        .close(deals.clone())
        .handle(&scene.who(CLOSER), request)
        .await
        .unwrap();
    let ClosingAttempt::Incomplete(missing) = response.data else {
        panic!("closed");
    };
    use MissingDealField::{Buyer, ClosedOn, Fee, PropertyTitle, ValueCents};
    assert_eq!(
        missing.deal,
        [PropertyTitle, ValueCents, Fee, Buyer, ClosedOn]
    );
    assert_eq!(missing.contacts.len(), 1);
    assert_eq!(
        missing.contacts[0].contact_id,
        scene.parties[0].party.contact_id
    );
    use MissingPartyField::{Address, Document, Rg};
    assert_eq!(missing.contacts[0].fields, [Document, Rg, Address]);
    assert!(deals.deals() == [scene.deal.clone()]);
    assert!(deals.events().is_empty());
}

#[tokio::test]
async fn a_closing_that_cannot_happen_says_why_and_changes_nothing() {
    let ready = [(PartyRole::Buyer, complete())];
    let refused = async |scene: &Scene, who: Actor, request| {
        let deals = scene.deals();
        let result = scene.close(deals.clone()).handle(&who, request).await;
        let error = result.err().unwrap();
        assert!(deals.deals() == [scene.deal.clone()]);
        assert!(deals.events().is_empty());
        (error.status().as_u16(), error.body().error.field)
    };
    let scene = Scene::new(None, &ready).await;
    let field = |name: &str| (422, Some(name.to_string()));
    let agreed = || scene.agreed();
    for (request, expected) in [
        (
            CloseDealRequest {
                closed_on: Some(today() + Duration::DAY),
                ..agreed()
            },
            field("closed_on"),
        ),
        (
            CloseDealRequest {
                closed_on: Date::from_calendar_date(202, time::Month::May, 1).ok(),
                ..agreed()
            },
            field("closed_on"),
        ),
        (
            CloseDealRequest {
                fee: Some(Fee::Amount(35_000_001)),
                ..agreed()
            },
            field("fee"),
        ),
        (
            CloseDealRequest {
                fee: Some(Fee::Amount(-1)),
                ..agreed()
            },
            field("fee"),
        ),
        (
            CloseDealRequest {
                version: 2,
                ..agreed()
            },
            (409, None),
        ),
    ] {
        assert_eq!(refused(&scene, scene.who(CLOSER), request).await, expected);
    }
    for permissions in [ASSISTANT, &["deal:close"], &["finance:access"]] {
        let who = scene.who(permissions);
        assert_eq!(refused(&scene, who, agreed()).await, (403, None));
    }
    let stranger = actor(Uuid::now_v7(), CLOSER);
    assert_eq!(refused(&scene, stranger, agreed()).await, (404, None));
    for ending in [closed(today()), Some(DealEnding::Lost(LossReason::Price))] {
        let scene = Scene::new(ending, &ready).await;
        let answer = refused(&scene, scene.who(CLOSER), scene.agreed()).await;
        assert_eq!(answer, (409, None));
    }
}

#[tokio::test]
async fn a_fee_of_zero_closes() {
    let scene = Scene::new(None, &[(PartyRole::Buyer, complete())]).await;
    let deals = scene.deals();
    let request = CloseDealRequest {
        fee: Some(Fee::Amount(0)),
        ..scene.agreed()
    };
    let closer = scene.who(CLOSER);
    let closing = scene.close(deals.clone()).handle(&closer, request).await;
    assert!(matches!(closing.unwrap().data, ClosingAttempt::Closed(_)));
    let payload = &events_of(&deals.events(), "deal.closed")[0].payload;
    assert_eq!(payload["fee_cents"], 0);
    assert_eq!(payload["fee_percentage"], "0.0000");
}

#[tokio::test]
async fn losing_needs_a_reason_and_only_the_other_one_has_a_text() {
    let people = [(PartyRole::Buyer, incomplete())];
    let open = || Scene::new(None, &people);
    let lose = async |scene: &Scene, who: Actor, version, reason, text: Option<&str>| {
        let deals = scene.deals();
        let request = LoseDealRequest {
            id: scene.deal.id(),
            version,
            reason,
            text: text.map(String::from),
            confirmed: HoldTakes::default(),
        };
        let result = LoseDealUseCase::new(scene.stages.clone(), deals.clone())
            .handle(&who, request)
            .await;
        (result.map(|response| response.data), deals)
    };
    for (reason, text) in [
        (LossReason::Price, None),
        (LossReason::Other, Some("Motivo reservado")),
    ] {
        let scene = open().await;
        let (lost, deals) = lose(&scene, scene.who(ASSISTANT), 1, reason, text).await;
        let lost = lost.unwrap();
        assert!(lost.is_lost());
        assert_eq!(lost.data().stage_id, scene.list[6].id());
        assert_eq!(
            deals.outcomes(),
            [HistoryChange::DealLost {
                reason: Some(reason),
                text: text.map(String::from)
            }]
        );
        let events = deals.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].payload["changes"],
            json!({ "stage_id": scene.list[6].id(), "loss_reason": reason.as_str() })
        );
    }
    let scene = open().await;
    let stranger = actor(Uuid::now_v7(), ASSISTANT);
    for (who, version, reason, text, status) in [
        (scene.who(ASSISTANT), 1, LossReason::Other, Some(" "), 422),
        (scene.who(ASSISTANT), 1, LossReason::Price, Some("a"), 422),
        (scene.who(ASSISTANT), 2, LossReason::Price, None, 409),
        (
            scene.who(&["customer:read"]),
            1,
            LossReason::Price,
            None,
            403,
        ),
        (stranger, 1, LossReason::Price, None, 404),
    ] {
        let (result, deals) = lose(&scene, who, version, reason, text).await;
        assert_eq!(result.err().unwrap().status().as_u16(), status);
        assert!(deals.events().is_empty());
    }
    for ending in [closed(today()), Some(DealEnding::Lost(LossReason::Price))] {
        let scene = Scene::new(ending, &[(PartyRole::Buyer, complete())]).await;
        let who = scene.who(CLOSER);
        let (result, _) = lose(&scene, who, 1, LossReason::Price, None).await;
        assert!(matches!(result, Err(UseCaseError::Refused(_))));
    }
}

#[tokio::test]
async fn reopening_needs_a_reason_and_names_the_closing_that_ended() {
    let ending = closed(today());
    let scene = Scene::new(ending, &[(PartyRole::Buyer, complete())]).await;
    let reopen = async |scene: &Scene, who: Actor, version, stage: Uuid, reason: &str| {
        let deals = scene.deals();
        let request = ReopenDealRequest {
            id: scene.deal.id(),
            version,
            stage_id: stage,
            reason: reason.into(),
        };
        let result = ReopenDealUseCase::new(scene.stages.clone(), deals.clone())
            .handle(&who, request)
            .await;
        (result.map(|response| response.data), deals)
    };
    let open = scene.list[2].id();
    let (reopened, deals) = reopen(&scene, scene.who(CLOSER), 1, open, "Erro no valor").await;
    let reopened = reopened.unwrap();
    assert!(reopened.data().ending.is_none());
    assert_eq!(reopened.data().stage_id, open);
    assert_eq!(
        deals.outcomes(),
        [HistoryChange::DealReopened {
            reason: Some("Erro no valor".into())
        }]
    );
    let events = deals.events();
    assert_eq!(
        events_of(&events, "deal.reopened")[0].payload,
        json!({ "deal_id": scene.deal.id(), "closing_id": scene.deal.closing().unwrap().id })
    );
    assert!(
        !json!(events_of(&events, "audit.recorded")[0].payload)
            .to_string()
            .contains("Erro no valor")
    );

    let stranger = actor(Uuid::now_v7(), CLOSER);
    for (who, version, stage, reason, status) in [
        (scene.who(CLOSER), 1, open, " ", 422),
        (scene.who(CLOSER), 1, scene.list[5].id(), "a", 422),
        (scene.who(CLOSER), 1, scene.list[6].id(), "a", 422),
        (scene.who(CLOSER), 1, Uuid::now_v7(), "a", 422),
        (scene.who(CLOSER), 2, open, "a", 409),
        (scene.who(ASSISTANT), 1, open, "a", 403),
        (stranger, 1, open, "a", 404),
    ] {
        let (result, deals) = reopen(&scene, who, version, stage, reason).await;
        assert_eq!(result.err().unwrap().status().as_u16(), status);
        assert!(deals.events().is_empty());
    }
    let scene = Scene::new(None, &[(PartyRole::Buyer, complete())]).await;
    let (result, _) = reopen(&scene, scene.who(CLOSER), 1, scene.list[2].id(), "a").await;
    assert!(matches!(result, Err(UseCaseError::Refused(_))));
}

#[tokio::test]
async fn a_rental_ends_and_is_reopened_in_its_own_funnel_and_finance_never_knows() {
    let people = [(PartyRole::Buyer, incomplete())];
    let scene = Scene::of(FunnelKind::Rent, None, &people).await;
    let closer = scene.who(CLOSER);
    let rented = |closed_on| CloseDealRequest {
        property_title: None,
        sale_value_cents: None,
        fee: None,
        closed_on,
        ..scene.agreed()
    };
    let deals = scene.deals();
    let closing = scene.close(deals.clone());
    let sale = closing.handle(&closer, scene.agreed()).await;
    assert_eq!(sale.err().unwrap().status().as_u16(), 422);
    let undated = closing.handle(&closer, rented(None)).await;
    let ClosingAttempt::Incomplete(missing) = undated.unwrap().data else {
        panic!("closed");
    };
    assert_eq!(missing.deal, [MissingDealField::ClosedOn]);
    assert!(missing.contacts.is_empty() && deals.events().is_empty());

    let response = closing.handle(&closer, rented(Some(today()))).await;
    let ClosingAttempt::Closed(deal) = response.unwrap().data else {
        panic!("incomplete");
    };
    assert_eq!(deal.data().stage_id, scene.list[6].id());
    assert_eq!(
        deals.outcomes(),
        [HistoryChange::DealClosed {
            sale_value_cents: None
        }]
    );
    let events = deals.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events_of(&events, "audit.recorded").len(), 1);

    let ended = Scene::of(FunnelKind::Rent, closed(today()), &people).await;
    let sale_stage = ended.stages.list(ended.deal.workspace_id()).await.unwrap()[2].id();
    for (stage_id, is_allowed) in [(sale_stage, false), (ended.list[2].id(), true)] {
        let deals = ended.deals();
        let request = ReopenDealRequest {
            id: ended.deal.id(),
            version: 1,
            stage_id,
            reason: "Engano".into(),
        };
        let reopened = ReopenDealUseCase::new(ended.stages.clone(), deals.clone())
            .handle(&ended.who(CLOSER), request)
            .await;
        assert_eq!(reopened.is_ok(), is_allowed);
        assert!(events_of(&deals.events(), "deal.reopened").is_empty());
    }

    let deals = scene.deals();
    let request = LoseDealRequest {
        id: scene.deal.id(),
        version: 1,
        reason: LossReason::BoughtElsewhere,
        text: None,
        confirmed: HoldTakes::default(),
    };
    let lost = LoseDealUseCase::new(scene.stages.clone(), deals)
        .handle(&scene.who(ASSISTANT), request)
        .await;
    assert_eq!(lost.unwrap().data.data().stage_id, scene.list[7].id());
}

#[test]
fn only_what_was_agreed_is_locked_after_closing() {
    let workspace_id = Uuid::now_v7();
    let open = deal_with(workspace_id, Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
    let base = DealData {
        ending: closed(today()),
        ..open.data().clone()
    };
    let deal = Deal::new(workspace_id, base.clone()).unwrap();
    for (data, locked) in [
        (base.clone(), false),
        (
            DealData {
                description: Some("Texto".into()),
                due_on: Some(today()),
                assignees: vec![Uuid::now_v7()],
                contract_url: Some("https://exemplo.com".into()),
                ..base.clone()
            },
            false,
        ),
        (
            DealData {
                value_cents: Some(1),
                ..base.clone()
            },
            true,
        ),
        (
            DealData {
                fee: Some(Fee::Amount(1)),
                ..base.clone()
            },
            true,
        ),
        (
            DealData {
                parties: vec![buyer(Uuid::now_v7())],
                ..base.clone()
            },
            true,
        ),
        (
            DealData {
                property: Property {
                    floor_plan: Some("Tipo A".into()),
                    ..Property::default()
                },
                ..base.clone()
            },
            true,
        ),
    ] {
        assert_eq!(deal.has_locked_changes(&data), locked);
        assert!(!open.has_locked_changes(&data));
    }
}
