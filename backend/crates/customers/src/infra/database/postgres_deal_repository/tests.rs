use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Actor, AuditAction, InMemoryStorage};
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;
use crate::application::audit::deal_event;
use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
use crate::application::repositories::traits::{HoldTakes, StageRepository};
use crate::application::scope::Scope;
use crate::context::CustomersContext;
use crate::enterprise::entities::{
    Closing, Contact, DealData, DealEnding, DealParty, Lead, LeadData, Stage, Utm,
};
use crate::enterprise::value_objects::{LeadIntent, PartyRole};
use crate::infra::database::PostgresStageRepository;
use crate::test_support::{
    actor, both_past_the_first_reading, buyer, deal_with, encryption, insert_contact, insert_deal,
    member, no_properties,
};

struct Scene {
    pool: PgPool,
    writer: Actor,
    repository: PostgresDealRepository,
    stages: Vec<Stage>,
    ana: Contact,
}

async fn scene(pool: PgPool) -> Scene {
    shared_kernel::migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    Scene {
        writer: actor(workspace_id, &[]),
        repository: PostgresDealRepository::new(
            pool.clone(),
            encryption(),
            Arc::new(InMemoryPropertyDirectory::default()),
            no_properties(),
        ),
        stages: PostgresStageRepository::new(pool.clone(), false)
            .list(workspace_id)
            .await
            .unwrap(),
        ana: insert_contact(&pool, workspace_id, "Ana Inventada").await,
        pool,
    }
}

impl Scene {
    fn event(&self, deal: &Deal) -> OutboxEvent {
        deal_event(&self.writer, AuditAction::Updated, None, deal).unwrap()
    }

    fn card(&self, stage_id: Uuid, contact_id: Uuid) -> NewCard {
        let deal = deal_with(
            self.writer.workspace_id(),
            stage_id,
            vec![buyer(contact_id)],
        );
        let lead = LeadData {
            contact_id,
            deal_id: deal.id(),
            intent: LeadIntent::Buy,
            source: None,
            campaign: None,
            utm: Utm::default(),
            property_of_interest: None,
            down_payment_cents: None,
            desired_installment_cents: None,
            message: None,
            received_at: clock::now(),
            external_reference: None,
        };
        NewCard {
            origin: None,
            contact: None,
            lead: Lead::new(self.writer.workspace_id(), lead).unwrap(),
            deal,
            linked: None,
        }
    }

    async fn add(&self, stage: usize) -> Deal {
        let card = self.card(self.stages[stage].id(), self.ana.id());
        self.repository
            .insert(
                Scope::everything_in(card.deal.workspace_id()),
                &card,
                self.writer.user_id(),
                None,
                &[self.event(&card.deal)],
            )
            .await
            .unwrap();
        card.deal
    }

    async fn place(
        &self,
        deal: &Deal,
        stage: usize,
        placement: Placement,
    ) -> Result<Deal, UseCaseError> {
        let after = deal.updated(DealData {
            stage_id: self.stages[stage].id(),
            ..deal.data().clone()
        })?;
        self.repository
            .place(
                Scope::everything_in(deal.workspace_id()),
                deal,
                &after,
                placement,
                self.writer.user_id(),
                None,
            )
            .await?;
        Ok(after)
    }

    async fn order(&self, stage: usize) -> Vec<Uuid> {
        sqlx::query_scalar(
            "SELECT id FROM customers.deals WHERE stage_id = $1 AND deleted_at IS NULL ORDER BY position",
        )
        .bind(self.stages[stage].id())
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_card_goes_to_the_top_and_a_failure_stores_nothing(pool: PgPool) {
    let scene = scene(pool).await;
    let first = scene.add(1).await;
    let second = scene.add(1).await;
    assert_eq!(scene.order(1).await, [second.id(), first.id()]);
    assert_eq!(scene.count("customers.leads").await, 2);
    assert_eq!(scene.count("kernel.outbox").await, 2);

    let foreign = insert_contact(&scene.pool, Uuid::now_v7(), "Bia Inventada").await;
    let elsewhere = PostgresStageRepository::new(scene.pool.clone(), false)
        .list(foreign.workspace_id())
        .await
        .unwrap()[0]
        .id();
    let new_contact = |mut card: NewCard| {
        let now = clock::now();
        let contact =
            Contact::new(scene.writer.workspace_id(), scene.ana.data().clone(), now).unwrap();
        let party = vec![buyer(contact.id())];
        card = scene.card(card.deal.data().stage_id, contact.id());
        assert!(card.deal.data().parties == party);
        card.contact = Some(contact);
        card
    };
    for (field, card) in [
        ("contact_id", scene.card(scene.stages[0].id(), foreign.id())),
        (
            "stage_id",
            new_contact(scene.card(elsewhere, scene.ana.id())),
        ),
    ] {
        let error = scene
            .repository
            .insert(
                Scope::everything_in(card.deal.workspace_id()),
                &card,
                scene.writer.user_id(),
                None,
                &[scene.event(&card.deal)],
            )
            .await
            .err()
            .unwrap();
        assert_eq!(error.status().as_u16(), 422);
        assert_eq!(error.body().error.field.as_deref(), Some(field));
    }
    assert_eq!(scene.count("customers.contacts").await, 2);
    assert_eq!(scene.count("customers.deals").await, 2);
    assert_eq!(scene.count("customers.leads").await, 2);
    assert_eq!(scene.count("kernel.outbox").await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_card_goes_first_last_or_right_after_another_even_without_free_space(pool: PgPool) {
    let scene = scene(pool).await;
    let mut deals = Vec::new();
    for _ in 0..3 {
        deals.push(insert_deal(&scene.pool, &[&scene.ana]).await);
    }
    let [a, b, c] = [0, 1, 2].map(|index: usize| deals[index].clone());
    let d = scene.add(1).await;

    let d = scene.place(&d, 0, Placement::After(a.id())).await.unwrap();
    assert_eq!(scene.order(0).await, [a.id(), d.id(), b.id(), c.id()]);
    let unmoved = scene
        .repository
        .find_by_id(Scope::everything_in(a.workspace_id()), a.id())
        .await;
    assert_eq!(unmoved.unwrap().unwrap().version(), a.version());

    let a = scene.place(&a, 0, Placement::Last).await.unwrap();
    assert_eq!(scene.order(0).await, [d.id(), b.id(), c.id(), a.id()]);
    let c = scene.place(&c, 0, Placement::First).await.unwrap();
    assert_eq!(scene.order(0).await, [c.id(), d.id(), b.id(), a.id()]);
    let d = scene.place(&d, 0, Placement::After(c.id())).await.unwrap();
    assert_eq!(scene.order(0).await, [c.id(), d.id(), b.id(), a.id()]);
    let d = scene.place(&d, 0, Placement::After(a.id())).await.unwrap();
    assert_eq!(scene.order(0).await, [c.id(), b.id(), a.id(), d.id()]);

    let far = scene.add(2).await;
    for anchor in [far.id(), Uuid::now_v7()] {
        let error = scene.place(&d, 0, Placement::After(anchor)).await;
        assert_eq!(error.unwrap_err().status().as_u16(), 409);
    }
    assert_eq!(scene.order(0).await, [c.id(), b.id(), a.id(), d.id()]);
}

#[sqlx::test(migrations = "./migrations")]
async fn twenty_simultaneous_moves_lose_no_card_and_repeat_no_position(pool: PgPool) {
    let scene = std::sync::Arc::new(scene(pool).await);
    let mut deals = Vec::new();
    for _ in 0..20 {
        deals.push(insert_deal(&scene.pool, &[&scene.ana]).await);
    }
    let anchor = scene.add(1).await.id();
    let moves: Vec<_> = deals
        .iter()
        .cloned()
        .enumerate()
        .map(|(index, deal)| {
            let scene = scene.clone();
            tokio::spawn(async move {
                let (stage, placement) = match index % 4 {
                    0 => (1, Placement::First),
                    1 => (1, Placement::After(anchor)),
                    2 => (0, Placement::Last),
                    _ => (1, Placement::Last),
                };
                scene.place(&deal, stage, placement).await
            })
        })
        .collect();
    for one in moves {
        one.await.unwrap().unwrap();
    }

    let mut found = [scene.order(0).await, scene.order(1).await].concat();
    assert_eq!(scene.order(0).await.len(), 5);
    found.sort();
    let mut expected: Vec<Uuid> = deals.iter().map(Deal::id).chain([anchor]).collect();
    expected.sort();
    assert_eq!(found, expected);
    let positions: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT (stage_id, position)) FROM customers.deals WHERE deleted_at IS NULL",
    )
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert_eq!(positions, 21);

    let one = scene.add(0).await;
    let races: Vec<_> = (0..20)
        .map(|index| {
            let (scene, one) = (scene.clone(), one.clone());
            tokio::spawn(
                async move { scene.place(&one, index % 2, Placement::First).await.is_ok() },
            )
        })
        .collect();
    let mut won = 0;
    for race in races {
        won += usize::from(race.await.unwrap());
    }
    assert_eq!(won, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_edit_read_before_a_reorder_does_not_bring_the_old_position_back(pool: PgPool) {
    let scene = scene(pool).await;
    let a = insert_deal(&scene.pool, &[&scene.ana]).await;
    let b = insert_deal(&scene.pool, &[&scene.ana]).await;
    let c = scene.add(1).await;
    let edited = b
        .updated(DealData {
            value_cents: Some(1),
            ..b.data().clone()
        })
        .unwrap();
    scene.place(&c, 0, Placement::After(a.id())).await.unwrap();

    scene
        .repository
        .update(
            Scope::everything_in(b.workspace_id()),
            DealEdit {
                receivers: &[],
                before: &b,
                after: &edited,
                linked: None,
                event: &scene.event(&edited),
            },
            scene.writer.user_id(),
        )
        .await
        .unwrap();

    assert_eq!(scene.order(0).await, [a.id(), c.id(), b.id()]);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_date_of_the_simple_stage_changes_only_with_it(pool: PgPool) {
    let scene = scene(pool.clone()).await;
    let since = async || -> Option<time::OffsetDateTime> {
        sqlx::query_scalar("SELECT simple_stage_since FROM customers.deals")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let run = async |sql: &'static str| {
        sqlx::query(sql).execute(&pool).await.unwrap();
    };
    let mut deal = scene.add(0).await;
    let first = since().await.unwrap();
    run("UPDATE customers.stages SET simple_stage = 'visit' WHERE position = 3").await;
    deal = scene.place(&deal, 2, Placement::Last).await.unwrap();
    let visited = since().await.unwrap();
    assert!(visited > first);
    // From "Visita" to "Proposta", which the captor also reads as a visit.
    deal = scene.place(&deal, 3, Placement::Last).await.unwrap();
    assert_eq!(since().await, Some(visited));
    run("UPDATE customers.stages SET simple_stage = 'proposal' WHERE position = 3").await;
    assert_eq!(since().await, Some(visited));

    // One of before the date has none until it moves.
    run("UPDATE customers.deals SET simple_stage_since = NULL").await;
    deal = scene.place(&deal, 3, Placement::First).await.unwrap();
    assert_eq!(since().await, None);
    scene.place(&deal, 4, Placement::Last).await.unwrap();
    assert!(since().await.unwrap() > visited);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_removed_deal_leaves_the_board_and_keeps_its_contact(pool: PgPool) {
    let scene = scene(pool).await;
    let deal = insert_deal(&scene.pool, &[&scene.ana]).await;
    let intruder = Deal::restore(deal.id(), Uuid::now_v7(), 1, deal.data().clone());
    let refused = scene
        .repository
        .remove(
            Scope::everything_in(intruder.workspace_id()),
            &intruder,
            &scene.event(&deal),
        )
        .await;
    assert_eq!(refused.unwrap_err().status().as_u16(), 409);

    scene
        .repository
        .remove(
            Scope::everything_in(deal.workspace_id()),
            &deal,
            &scene.event(&deal),
        )
        .await
        .unwrap();

    assert!(scene.order(0).await.is_empty());
    let found = scene
        .repository
        .find_by_id(Scope::everything_in(deal.workspace_id()), deal.id());
    assert!(found.await.unwrap().is_none());
    assert_eq!(
        scene
            .count("customers.contacts WHERE deleted_at IS NULL")
            .await,
        1
    );
    let again = scene
        .repository
        .remove(
            Scope::everything_in(deal.workspace_id()),
            &deal,
            &scene.event(&deal),
        )
        .await;
    assert_eq!(again.unwrap_err().status().as_u16(), 409);
    assert_eq!(scene.count("kernel.outbox").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_party_of_another_workspace_is_422_and_changes_nothing(pool: PgPool) {
    let scene = scene(pool).await;
    let deal = insert_deal(&scene.pool, &[&scene.ana]).await;
    let foreign = insert_contact(&scene.pool, Uuid::now_v7(), "Bia Inventada").await;
    let after = deal
        .updated(DealData {
            parties: vec![DealParty {
                contact_id: foreign.id(),
                role: PartyRole::Seller,
            }],
            ..deal.data().clone()
        })
        .unwrap();

    let error = scene
        .repository
        .update(
            Scope::everything_in(deal.workspace_id()),
            DealEdit {
                receivers: &[],
                before: &deal,
                after: &after,
                linked: None,
                event: &scene.event(&after),
            },
            scene.writer.user_id(),
        )
        .await
        .unwrap_err();

    assert_eq!(error.status().as_u16(), 422);
    assert_eq!(error.body().error.field.as_deref(), Some("parties"));
    let found = scene
        .repository
        .find_by_id(Scope::everything_in(deal.workspace_id()), deal.id());
    assert!(found.await.unwrap() == Some(deal));
    assert_eq!(scene.count("kernel.outbox").await, 0);
}

fn app(pool: &PgPool, members: InMemoryMemberDirectory) -> Router {
    let context = CustomersContext {
        property_directory: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        property_lock: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        managers: Arc::new(crate::infra::database::TheseManagers::default()),
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(members),
        deal_stopped_after_days: 7,
        storage: Arc::new(InMemoryStorage::default()),
        passwords: Arc::new(crate::application::ports::fakes::FakePasswordCheck),
        properties: crate::test_support::no_properties(),
        site_form_limits: Default::default(),
        departures: Default::default(),
        referrals_enabled: false,
        visits_enabled: false,
        property_visits_enabled: false,
        property_match_enabled: false,
        proposals_enabled: false,
        rent_funnel_enabled: false,
        owner_notice_retention: None,
        limits: Arc::new(crate::application::ports::fakes::InMemoryLimits::default()),
    };
    crate::infra::http::router(&context)
}

async fn send(app: &Router, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .extension(who.clone())
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_reaches_no_deal_lead_or_stage_over_http(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let all = [
        "customer:read",
        "customer:write",
        "customer:document",
        "workspace:write",
    ];
    let ana = actor(Uuid::now_v7(), &all);
    let bia = actor(Uuid::now_v7(), &all);
    let ana_member = member("Ana Inventada", true);
    let members = InMemoryMemberDirectory::default().with(ana.workspace_id(), ana_member.clone());
    let app = app(&pool, members);
    let send = async |who: &Actor, method: &str, uri: &str, body: Value| {
        send(&app, who, method, uri, body).await
    };

    let card = json!({ "name": "Ana Inventada", "whatsapp": "62900000001", "intent": "buy" });
    let (status, created) = send(&ana, "POST", "/deals", card.clone()).await;
    assert_eq!(status, 201, "{created}");
    let deal_id = created["data"]["id"].as_str().unwrap().to_string();
    let (lead_id, contact_id): (Uuid, Uuid) =
        sqlx::query_as("SELECT id, contact_id FROM customers.leads WHERE deal_id = $1::uuid")
            .bind(&deal_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let ana_stages = send(&ana, "GET", "/stages", json!({})).await.1["data"].clone();
    let ana_open = ana_stages[1]["id"].as_str().unwrap().to_string();
    let bia_stages = send(&bia, "GET", "/stages", json!({})).await.1["data"].clone();
    let bia_open = bia_stages[1]["id"].as_str().unwrap().to_string();
    let (_, own) = send(&bia, "POST", "/deals", card.clone()).await;
    let own_id = own["data"]["id"].as_str().unwrap().to_string();
    let own_version = own["data"]["version"].clone();

    let deal = format!("/deals/{deal_id}");
    for (method, uri, body) in [
        ("GET", deal.clone(), json!({})),
        (
            "PATCH",
            deal.clone(),
            json!({ "version": 1, "value_cents": 1 }),
        ),
        ("DELETE", deal.clone(), json!({})),
        (
            "POST",
            format!("{deal}/place"),
            json!({ "version": 1, "stage_id": bia_open, "place": "first" }),
        ),
        (
            "PATCH",
            format!("/leads/{lead_id}"),
            json!({ "version": 1, "campaign": "Invasão" }),
        ),
        (
            "PATCH",
            format!("/stages/{ana_open}"),
            json!({ "name": "Invadida" }),
        ),
        ("DELETE", format!("/stages/{ana_open}"), json!({})),
    ] {
        let (status, answer) = send(&bia, method, &uri, body).await;
        assert_eq!(status, 404, "{method} {uri}: {answer}");
    }
    for uri in [
        "/deals".to_string(),
        "/deals/board".to_string(),
        format!("/deals?contact_id={contact_id}"),
    ] {
        let (status, answer) = send(&bia, "GET", &uri, json!({})).await;
        assert_eq!(status, 200, "{uri}");
        assert!(!answer.to_string().contains(&deal_id), "{uri}: {answer}");
    }
    let own_deal = format!("/deals/{own_id}");
    for (method, uri, body) in [
        (
            "POST",
            "/deals".to_string(),
            json!({ "contact_id": contact_id, "intent": "buy" }),
        ),
        (
            "POST",
            "/deals".to_string(),
            json!({ "name": "Bia", "whatsapp": "62900000002", "intent": "buy", "stage_id": ana_open }),
        ),
        (
            "PATCH",
            own_deal.clone(),
            json!({ "version": own_version, "parties": [{ "contact_id": contact_id, "role": "buyer" }] }),
        ),
        (
            "PATCH",
            own_deal.clone(),
            json!({ "version": own_version, "assignee_ids": [ana_member.id] }),
        ),
        (
            "POST",
            format!("{own_deal}/place"),
            json!({ "version": own_version, "stage_id": ana_open, "place": "first" }),
        ),
        (
            "POST",
            format!("{own_deal}/place"),
            json!({ "version": own_version, "stage_id": bia_open, "place": "after", "after_deal_id": deal_id }),
        ),
        (
            "PUT",
            "/stages/order".to_string(),
            json!({ "stage_ids": [ana_stages[3]["id"], ana_stages[2]["id"], ana_stages[1]["id"], ana_stages[4]["id"]] }),
        ),
    ] {
        let (status, answer) = send(&bia, method, &uri, body.clone()).await;
        assert!(
            (400..500).contains(&status),
            "{method} {uri} {body}: {status} {answer}"
        );
    }

    let (status, after) = send(&ana, "GET", &deal, json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(after["data"]["version"], created["data"]["version"]);
    assert_eq!(
        send(&ana, "GET", "/stages", json!({})).await.1["data"],
        ana_stages
    );
    let foreign: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customers.deal_parties p JOIN customers.deals d ON d.id = p.deal_id \
         WHERE d.workspace_id = $1 AND p.contact_id = $2",
    )
    .bind(bia.workspace_id())
    .bind(contact_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(foreign, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_closings_of_the_same_version_store_and_publish_only_the_first(pool: PgPool) {
    let scene = scene(pool).await;
    let deal = scene.add(0).await;
    let close = async || {
        let closing = Closing {
            id: Uuid::now_v7(),
            closed_on: clock::business_date(clock::now()),
        };
        let after = deal
            .updated(DealData {
                stage_id: scene.stages[5].id(),
                ending: Some(DealEnding::Closed(closing)),
                ..deal.data().clone()
            })
            .unwrap();
        let events = [OutboxEvent::new(
            deal.workspace_id(),
            outbox::DEAL_CLOSED,
            serde_json::json!({ "closing_id": closing.id }),
        )];
        let outcome = DealOutcome {
            actor: &scene.writer,
            before: &deal,
            after: &after,
            change: HistoryChange::DealClosed {
                sale_value_cents: Some(1),
            },
            checked_contacts: Vec::new(),
            events: &events,
            requests: None,
            confirmed: HoldTakes::default(),
        };
        scene
            .repository
            .conclude(
                Scope::everything_in(outcome.after.workspace_id()),
                outcome,
                scene.writer.user_id(),
            )
            .await
            .map(|()| closing)
    };

    let first = close().await.unwrap();
    let second = close().await.unwrap_err();

    assert_eq!(second.status().as_u16(), 409);
    let found = scene
        .repository
        .find_by_id(Scope::everything_in(deal.workspace_id()), deal.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.closing(), Some(first));
    let closed = "kernel.outbox WHERE event_type = 'deal.closed'";
    assert_eq!(scene.count(closed).await, 1);
    let history = "customers.activities WHERE kind = 'deal_closed'";
    assert_eq!(scene.count(history).await, 1);
}

const BROKER: &[&str] = &["customer:read", "customer:write"];

/// Contacts, deals, leads, history and events.
async fn stored(pool: &PgPool) -> [i64; 5] {
    sqlx::query_scalar::<_, Vec<i64>>(
        "SELECT ARRAY[(SELECT count(*) FROM customers.contacts), (SELECT count(*) FROM customers.deals), \
         (SELECT count(*) FROM customers.leads), (SELECT count(*) FROM customers.activities), \
         (SELECT count(*) FROM kernel.outbox)]",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .try_into()
    .unwrap()
}

fn new_deal(action_id: Option<Uuid>) -> Value {
    json!({
        "action_id": action_id,
        "name": "Ana Inventada",
        "whatsapp": "62900000001",
        "intent": "buy",
        "value_cents": 35_000_000,
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deal_sent_again_is_the_first_one_with_its_customer(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let app = app(&pool, InMemoryMemberDirectory::default());
    let broker = actor(Uuid::now_v7(), BROKER);
    let post = async |who: &Actor, body: Value| send(&app, who, "POST", "/deals", body).await;
    let code = Some(Uuid::now_v7());

    let first = post(&broker, new_deal(code)).await;
    assert_eq!(first.0, 201, "{}", first.1);
    let once = stored(&pool).await;
    assert_eq!(once[..3], [1, 1, 1]);
    assert_eq!(post(&broker, new_deal(code)).await, first);
    assert_eq!(stored(&pool).await, once);

    for (field, value) in [
        ("name", json!("Bia Inventada")),
        ("whatsapp", json!("62900000002")),
        ("value_cents", json!(1)),
        ("whatsapp", json!("123")),
    ] {
        let mut other = new_deal(code);
        other[field] = value;
        let (status, answer) = post(&broker, other).await;
        assert_eq!(status, 409, "{field}: {answer}");
        assert_eq!(answer["error"]["code"], "refused");
        assert!(!answer.to_string().contains("Inventada"));
    }
    let colleague = actor(broker.workspace_id(), BROKER);
    assert_eq!(post(&colleague, new_deal(code)).await.0, 404);
    let reader = actor(broker.workspace_id(), &["customer:read"]);
    assert_eq!(post(&reader, new_deal(code)).await.0, 403);
    let mut invalid = new_deal(None);
    invalid["action_id"] = json!("abc");
    assert_eq!(post(&broker, invalid).await.0, 422);
    assert_eq!(stored(&pool).await, once);

    // Another account never meets it, and without a code, or with another one, each request is another deal.
    let stranger = actor(Uuid::now_v7(), BROKER);
    for (who, code) in [
        (&stranger, code),
        (&broker, None),
        (&broker, None),
        (&broker, Some(Uuid::now_v7())),
    ] {
        let (status, other) = post(who, new_deal(code)).await;
        assert_eq!(status, 201, "{other}");
        assert_ne!(other["data"]["id"], first.1["data"]["id"]);
    }
    assert_eq!(stored(&pool).await[..3], [5, 5, 5]);

    // As it is now: moved meanwhile, and then removed.
    let stages = send(&app, &broker, "GET", "/stages", json!({})).await.1;
    let deal = format!("/deals/{}", first.1["data"]["id"].as_str().unwrap());
    let place = json!({ "version": first.1["data"]["version"], "stage_id": stages["data"][1]["id"], "place": "first" });
    let moved = send(&app, &broker, "POST", &format!("{deal}/place"), place).await;
    assert_eq!(moved.0, 200, "{}", moved.1);
    let again = post(&broker, new_deal(code)).await;
    assert_eq!(again.0, 201);
    assert_eq!(again.1["data"]["stage_id"], stages["data"][1]["id"]);
    sqlx::query("UPDATE customers.deals SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let before = stored(&pool).await;
    assert_eq!(post(&broker, new_deal(code)).await.0, 404);
    assert_eq!(stored(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_same_deal_at_the_same_time_is_registered_once(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let app = app(&pool, InMemoryMemberDirectory::default());
    let broker = actor(Uuid::now_v7(), BROKER);
    // The stages of a new account are written by the first reading.
    let stages = send(&app, &broker, "GET", "/stages", json!({})).await;
    assert_eq!(stages.0, 200);
    for round in 1..=5 {
        let body = new_deal(Some(Uuid::now_v7()));
        let (one, other) = both_past_the_first_reading(
            &pool,
            send(&app, &broker, "POST", "/deals", body.clone()),
            send(&app, &broker, "POST", "/deals", body.clone()),
        )
        .await;
        assert_eq!(one.0, 201, "{}", one.1);
        assert_eq!(one, other);
        assert_eq!(stored(&pool).await[..3], [round, round, round]);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deal_that_waits_for_a_customer_who_leaves_registers_nothing(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let app = app(&pool, InMemoryMemberDirectory::default());
    let broker = actor(Uuid::now_v7(), BROKER);
    let post = async |body: Value| send(&app, &broker, "POST", "/deals", body).await;
    let stays = insert_contact(&pool, broker.workspace_id(), "Bia Inventada").await;
    // The stages of a new account are written by the first reading.
    send(&app, &broker, "GET", "/stages", json!({})).await;

    for merged_into in [None, Some(stays.id())] {
        let leaves = insert_contact(&pool, broker.workspace_id(), "Ana Inventada").await;
        let code = Uuid::now_v7();
        let of = |id: Uuid| json!({ "action_id": code, "contact_id": id, "intent": "buy" });
        let before = stored(&pool).await;

        let mut leaving = pool.begin().await.unwrap();
        sqlx::query(
            "UPDATE customers.contacts SET deleted_at = now(), merged_into_id = $2 WHERE id = $1",
        )
        .bind(leaves.id())
        .bind(merged_into)
        .execute(&mut *leaving)
        .await
        .unwrap();
        let release = async {
            let mut is_waiting = false;
            for _ in 0..500 {
                is_waiting = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
                     WHERE datname = current_database() AND wait_event_type = 'Lock')",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                if is_waiting {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            leaving.commit().await.unwrap();
            is_waiting
        };
        let (sent, is_waiting) = tokio::join!(post(of(leaves.id())), release);
        assert!(is_waiting);
        for (status, answer) in [sent, post(of(leaves.id())).await] {
            assert_eq!(status, 422, "{answer}");
            assert_eq!(answer["error"]["field"], "contact_id");
        }
        assert_eq!(stored(&pool).await, before);

        // The code was not spent: it registers the deal of who stays.
        let (status, answer) = post(of(stays.id())).await;
        assert_eq!(status, 201, "{answer}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn neither_the_code_nor_the_content_of_an_attempt_is_kept(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let app = app(&pool, InMemoryMemberDirectory::default());
    let broker = actor(Uuid::now_v7(), BROKER);
    let codes = [Uuid::now_v7(), Uuid::now_v7()];
    for code in codes {
        let sent = send(&app, &broker, "POST", "/deals", new_deal(Some(code))).await;
        assert_eq!(sent.0, 201, "{}", sent.1);
    }
    let rows: Vec<(String, Vec<u8>)> =
        sqlx::query_as("SELECT d::text, action_content_hash FROM customers.deals d")
            .fetch_all(&pool)
            .await
            .unwrap();
    // The same content under two codes looks like two contents.
    assert_ne!(rows[0].1, rows[1].1);
    for (row, _) in rows {
        assert!(!row.contains("Ana") && !row.contains("62900000001"));
        assert!(codes.iter().all(|code| !row.contains(&code.to_string())));
    }
}
