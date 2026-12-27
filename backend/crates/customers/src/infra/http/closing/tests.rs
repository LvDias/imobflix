use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, InMemoryStorage, clock};
use sqlx::PgPool;
use time::Date;
use time::macros::date;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::fakes::{InMemoryLimits, InMemoryMemberDirectory};
use crate::context::CustomersContext;
use crate::enterprise::entities::{ActivityContent, Contact, Deal};
use crate::infra::database::contacts;
use crate::test_support::{
    activities_of_deal, actor, encryption, full_contact_data, insert_contact, insert_deal, member,
};

const BROKER: &[&str] = &[
    "customer:read",
    "customer:write",
    "customer:document",
    "deal:close",
];
const ASSISTANT: &[&str] = &["customer:read", "customer:write"];

struct Scene {
    pool: PgPool,
    app: Router,
    broker: Actor,
    assistant: Actor,
    stages: Vec<Uuid>,
    ana: Contact,
    member_id: Uuid,
    deal: Deal,
    uri: String,
}

async fn send(app: &Router, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app
        .clone()
        .layer(Extension(who.clone()))
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn scene(pool: PgPool) -> Scene {
    shared_kernel::migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let bia = member("Bia Inventada", true);
    let member_id = bia.id;
    let app = crate::infra::http::router(&CustomersContext {
        property_directory: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        property_lock: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        managers: Arc::new(crate::infra::database::TheseManagers::default()),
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
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(InMemoryMemberDirectory::default().with(workspace_id, bia)),
        limits: Arc::new(InMemoryLimits::default()),
        storage: Arc::new(InMemoryStorage::default()),
        deal_stopped_after_days: 7,
    });
    let ana = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
    let mut conn = pool.acquire().await.unwrap();
    contacts::insert(&mut conn, &encryption(), &ana, None)
        .await
        .unwrap();
    drop(conn);
    let deal = insert_deal(&pool, &[&ana]).await;
    let stages = sqlx::query_scalar(
        "SELECT id FROM customers.stages WHERE workspace_id = $1 ORDER BY position",
    )
    .bind(workspace_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    Scene {
        app,
        broker: actor(workspace_id, BROKER),
        assistant: actor(workspace_id, ASSISTANT),
        stages,
        ana,
        member_id,
        uri: format!("/deals/{}", deal.id()),
        deal,
        pool,
    }
}

/// As a value of its own in a row or in a JSON: an id or a time may have the same digits inside.
fn has_number(stored: &str, number: &str) -> bool {
    ["\"", " ", ","]
        .iter()
        .any(|before| stored.contains(&format!("{before}{number}")))
}

fn agreed(version: i64) -> Value {
    json!({
        "version": version,
        "property_title": "Casa Inventada",
        "sale_value_cents": 35_000_000,
        "fee": { "percentage": "2.6" },
        "closed_on": "2026-12-20",
    })
}

impl Scene {
    async fn post(&self, who: &Actor, action: &str, body: Value) -> (u16, Value) {
        let uri = format!("{}/{action}", self.uri);
        send(&self.app, who, "POST", &uri, body).await
    }

    async fn patch(&self, who: &Actor, body: Value) -> (u16, Value) {
        send(&self.app, who, "PATCH", &self.uri, body).await
    }

    async fn open(&self, who: &Actor) -> Value {
        let (status, body) = send(&self.app, who, "GET", &self.uri, json!({})).await;
        assert_eq!(status, 200, "{body}");
        body["data"].clone()
    }

    async fn published(&self, event_type: &str) -> Vec<Value> {
        sqlx::query_scalar("SELECT payload FROM kernel.outbox WHERE event_type = $1 ORDER BY id")
            .bind(event_type)
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_closing_before_the_first_contact_has_no_days_to_close(pool: PgPool) {
    let scene = scene(pool).await;
    for (version, closed_on, days) in [
        (1, "2026-11-20", Value::Null),
        (3, "2026-11-30", Value::Null),
        (5, "2026-12-01", json!(0)),
        (7, "2026-12-02", json!(1)),
    ] {
        let mut body = agreed(version);
        body["closed_on"] = json!(closed_on);
        let (status, closed) = scene.post(&scene.broker, "close", body).await;
        assert_eq!(status, 200, "{closed}");
        let deal = scene.open(&scene.broker).await;
        assert_eq!(deal["closed_on"], closed_on);
        assert_eq!(deal["days_to_close"], days, "{closed_on}");
        let reopening =
            json!({ "version": version + 1, "stage_id": scene.stages[4], "reason": "Data errada" });
        let (status, reopened) = scene.post(&scene.broker, "reopen", reopening).await;
        assert_eq!(status, 200, "{reopened}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deal_closes_locks_reopens_and_closes_again_with_a_new_closing(pool: PgPool) {
    let scene = scene(pool).await;
    let broker = &scene.broker;
    let before = scene.open(broker).await;
    assert_eq!(
        before["missing"],
        json!({ "deal": ["property_title", "value_cents", "fee"], "contacts": [] })
    );
    assert_eq!(before["fee"], Value::Null);

    let (status, closed) = scene.post(broker, "close", agreed(1)).await;
    assert_eq!(status, 200, "{closed}");
    assert_eq!(closed["data"]["version"], 2);
    assert_eq!(closed["data"]["stage_id"], json!(scene.stages[5]));
    let deal = scene.open(broker).await;
    assert_eq!(deal["closed_on"], "2026-12-20");
    assert_eq!(deal["days_to_close"], 19);
    assert_eq!(deal["missing"], Value::Null);
    assert_eq!(
        deal["fee"],
        json!({ "typed": "percentage", "amount_cents": 910_000, "percentage": "2.6000" })
    );
    let (_, list) = send(&scene.app, broker, "GET", "/deals", json!({})).await;
    assert_eq!(list["data"][0]["closed_on"], "2026-12-20");

    for change in [
        json!({ "property_title": "Outra" }),
        json!({ "development": "Outro" }),
        json!({ "value_cents": 1 }),
        json!({ "fee": { "amount_cents": 1 } }),
        json!({ "fee": null }),
        json!({ "parties": [{ "contact_id": scene.ana.id(), "role": "seller" }] }),
    ] {
        let mut body = change;
        body["version"] = json!(2);
        let (status, answer) = scene.patch(broker, body.clone()).await;
        assert_eq!(
            (status, &answer["error"]["code"]),
            (409, &json!("refused")),
            "{body}"
        );
    }
    let free = json!({
        "version": 2,
        "value_cents": 35_000_000,
        "description": "Texto",
        "due_on": "2027-01-10",
        "contract_url": "https://exemplo.com/contrato",
    });
    assert_eq!(scene.patch(broker, free).await.0, 200);

    let call = json!({
        "deal_id": scene.deal.id(), "kind": "note", "text": "Texto",
        "occurred_at": "2026-12-01T12:00:00-03:00",
    });
    let follow_up = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": scene.member_id,
        "contact_id": scene.ana.id(), "deal_id": scene.deal.id(),
    });
    for (uri, body) in [("/activities", call), ("/follow-ups", follow_up)] {
        let (status, answer) = send(&scene.app, broker, "POST", uri, body).await;
        assert_eq!(status, 201, "{uri}: {answer}");
    }

    let upload = Request::builder()
        .method("POST")
        .uri(format!(
            "/contact-documents?kind=proof_of_income&contact_id={}&deal_id={}",
            scene.ana.id(),
            scene.deal.id()
        ))
        .header("X-File-Name", "inventado.pdf")
        .body(Body::from("%PDF-1.7 inventado"))
        .unwrap();
    let app = scene.app.clone().layer(Extension(broker.clone()));
    assert_eq!(app.oneshot(upload).await.unwrap().status(), 201);

    let reopen = json!({ "version": 3, "stage_id": scene.stages[4], "reason": "Valor errado" });
    let (status, reopened) = scene.post(broker, "reopen", reopen).await;
    assert_eq!(status, 200, "{reopened}");
    let deal = scene.open(broker).await;
    assert_eq!(deal["closed_on"], Value::Null);
    assert_eq!(deal["missing"], json!({ "deal": [], "contacts": [] }));
    assert_eq!(scene.post(broker, "close", agreed(4)).await.0, 200);

    let closed = scene.published("deal.closed").await;
    let reopened = scene.published("deal.reopened").await;
    assert_eq!((closed.len(), reopened.len()), (2, 1));
    assert_eq!(closed[0]["closing_id"], reopened[0]["closing_id"]);
    assert_ne!(closed[0]["closing_id"], closed[1]["closing_id"]);

    let (workspace_id, deal_id) = (scene.deal.workspace_id(), scene.deal.id());
    let history: Vec<String> = activities_of_deal(&scene.pool, workspace_id, deal_id)
        .await
        .iter()
        .filter_map(|activity| match &activity.data().content {
            ActivityContent::History { change, .. } => Some(format!("{change:?}")),
            ActivityContent::Record { .. } => None,
        })
        .collect();
    assert_eq!(
        history,
        [
            "DealCreated",
            "ValueChanged",
            "DealClosed",
            "DealReopened",
            "DealClosed"
        ]
    );
    let stored: String = sqlx::query_scalar(
        "SELECT string_agg(a::text, ' ') || (SELECT string_agg(payload::text, ' ') \
         FROM kernel.outbox WHERE event_type = 'audit.recorded') FROM customers.activities a",
    )
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert!(!has_number(&stored, "910000"), "{stored}");
    assert!(!has_number(&stored, "2.6"), "{stored}");
}

#[sqlx::test(migrations = "./migrations")]
async fn missing_data_comes_as_a_list_and_the_deal_stays(pool: PgPool) {
    let scene = scene(pool).await;
    let (workspace_id, broker) = (scene.deal.workspace_id(), &scene.broker);
    let bia = insert_contact(&scene.pool, workspace_id, "Bia Inventada").await;
    let parties = json!([
        { "contact_id": scene.ana.id(), "role": "buyer" },
        { "contact_id": bia.id(), "role": "co_buyer" },
    ]);
    let body = json!({ "version": 1, "parties": parties });
    assert_eq!(scene.patch(broker, body).await.0, 200);

    let (status, answer) = scene.post(broker, "close", json!({ "version": 2 })).await;
    assert_eq!(status, 422);
    let lacking = json!([
        { "contact_id": bia.id(), "name": "Bia Inventada", "fields": ["document", "rg", "address"] }
    ]);
    assert_eq!(
        answer["error"],
        json!({
            "code": "closing_incomplete",
            "message": "Faltam dados para fechar o negócio.",
            "field": null,
            "missing": {
                "deal": ["property_title", "value_cents", "fee", "closed_on"],
                "contacts": lacking,
            },
        })
    );
    for (field, value) in [
        ("fee", json!({ "percentage": "2,6" })),
        ("fee", json!({ "percentage": "100.5" })),
        ("closed_on", json!("2999-01-01")),
        ("closed_on", json!("20/12/2026")),
    ] {
        let mut body = agreed(2);
        body[field] = value;
        let status = scene.post(broker, "close", body).await.0;
        assert_eq!(status, 422, "{field}");
    }
    let deal = scene.open(broker).await;
    assert_eq!(
        (&deal["version"], &deal["value_cents"]),
        (&json!(2), &Value::Null)
    );
    assert!(scene.published("deal.closed").await.is_empty());

    let seen = scene.open(&scene.assistant).await;
    assert_eq!(
        seen["missing"]["deal"],
        json!(["property_title", "value_cents"])
    );
    assert_eq!(seen["missing"]["contacts"], lacking);
}

#[sqlx::test(migrations = "./migrations")]
async fn who_cannot_close_never_learns_the_fee_nor_the_contract(pool: PgPool) {
    let scene = scene(pool).await;
    let (broker, assistant) = (&scene.broker, &scene.assistant);
    let link = "https://exemplo.com/contrato-secreto";
    let typed = json!({
        "version": 1,
        "value_cents": 1_000_000,
        "fee": { "amount_cents": 654_321 },
        "contract_url": link,
    });
    assert_eq!(scene.patch(broker, typed).await.0, 200);
    let deal = scene.open(broker).await;
    assert_eq!(deal["contract_url"], link);
    assert_eq!(deal["fee"]["percentage"], "65.4321");

    let seen = scene.open(assistant).await;
    let keys = seen.as_object().unwrap();
    assert!(!keys.contains_key("fee") && !keys.contains_key("contract_url"));
    for body in [
        json!({ "version": 2, "fee": { "amount_cents": 1 } }),
        json!({ "version": 2, "fee": null }),
        json!({ "version": 2, "contract_url": null }),
    ] {
        assert_eq!(scene.patch(assistant, body).await.0, 403);
    }
    let lower = |version| json!({ "version": version, "value_cents": 100 });
    let (status, answer) = scene.patch(broker, lower(2)).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("fee")));
    assert_eq!(scene.patch(assistant, lower(2)).await.0, 200);

    for url in ["http://exemplo.com", "javascript:alert(1)"] {
        let (status, answer) = scene
            .patch(broker, json!({ "version": 3, "contract_url": url }))
            .await;
        assert_eq!(
            (status, &answer["error"]["field"]),
            (422, &json!("contract_url"))
        );
    }
    for (action, body) in [
        ("close", agreed(3)),
        (
            "reopen",
            json!({ "version": 3, "stage_id": scene.stages[1], "reason": "a" }),
        ),
    ] {
        let (status, answer) = scene.post(assistant, action, body).await;
        assert_eq!(status, 403);
        assert!(!answer.to_string().to_lowercase().contains("honor"));
    }
    let stored: String = sqlx::query_scalar(
        "SELECT string_agg(payload::text, ' ') || \
         (SELECT string_agg(a::text, ' ') FROM customers.activities a) FROM kernel.outbox",
    )
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert!(!has_number(&stored, "654321"), "{stored}");
    assert!(!stored.contains("contrato-secreto"), "{stored}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_lost_deal_shows_its_reason_until_it_goes_back_to_an_open_stage(pool: PgPool) {
    let scene = scene(pool).await;
    let who = &scene.assistant;
    let (status, answer) = scene
        .post(who, "lose", json!({ "version": 1, "reason": "x" }))
        .await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("reason")));
    let other = json!({ "version": 1, "reason": "other", "text": "Mudou de cidade" });
    assert_eq!(scene.post(who, "lose", other).await.0, 200);
    let deal = scene.open(who).await;
    assert_eq!(deal["loss_reason"], "other");
    assert_eq!(deal["stage_id"], json!(scene.stages[6]));
    let lost_on = async || -> Option<Date> {
        sqlx::query_scalar("SELECT lost_on FROM customers.deals WHERE lost_on IS NOT NULL")
            .fetch_optional(&scene.pool)
            .await
            .unwrap()
    };
    assert_eq!(lost_on().await, Some(clock::business_date(clock::now())));
    sqlx::query("UPDATE customers.deals SET lost_on = '2026-12-01' WHERE lost_on IS NOT NULL")
        .execute(&scene.pool)
        .await
        .unwrap();
    let (_, board) = send(&scene.app, who, "GET", "/deals/board", json!({})).await;
    assert_eq!(board["data"][6]["deals"][0]["loss_reason"], "other");

    assert_eq!(scene.post(&scene.broker, "close", agreed(2)).await.0, 409);
    let within = json!({ "version": 2, "stage_id": scene.stages[6], "place": "last" });
    assert_eq!(scene.post(who, "place", within).await.0, 200);
    assert_eq!(
        lost_on().await,
        Some(date!(2026 - 12 - 01)),
        "only a loss dates it"
    );
    assert_eq!(scene.open(who).await["loss_reason"], "other");
    let back = json!({ "version": 3, "stage_id": scene.stages[1], "place": "first" });
    assert_eq!(scene.post(who, "place", back).await.0, 200);
    assert_eq!(scene.open(who).await["loss_reason"], Value::Null);
    assert_eq!(lost_on().await, None);
    let again = json!({ "version": 4, "reason": "price" });
    assert_eq!(scene.post(who, "lose", again).await.0, 200);
    assert_eq!(lost_on().await, Some(clock::business_date(clock::now())));
    let (reason, text): (Value, String) =
        sqlx::query_as("SELECT details, body FROM customers.activities WHERE kind = 'deal_lost' ORDER BY id LIMIT 1")
            .fetch_one(&scene.pool)
            .await
            .unwrap();
    assert!(reason.to_string().contains("other"));
    assert_eq!(text, "Mudou de cidade");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_repeated_closing_publishes_one_event_and_another_workspace_reaches_nothing(
    pool: PgPool,
) {
    let scene = scene(pool).await;
    let stranger = actor(Uuid::now_v7(), BROKER);
    for (action, body) in [
        ("close", agreed(1)),
        ("lose", json!({ "version": 1, "reason": "price" })),
        (
            "reopen",
            json!({ "version": 1, "stage_id": scene.stages[1], "reason": "a" }),
        ),
    ] {
        assert_eq!(scene.post(&stranger, action, body).await.0, 404, "{action}");
    }

    let answers = tokio::join!(
        scene.post(&scene.broker, "close", agreed(1)),
        scene.post(&scene.broker, "close", agreed(1)),
        scene.post(&scene.broker, "close", agreed(1)),
    );
    let mut statuses = [answers.0.0, answers.1.0, answers.2.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409, 409]);
    assert_eq!(scene.post(&scene.broker, "close", agreed(1)).await.0, 409);
    assert_eq!(scene.published("deal.closed").await.len(), 1);

    let other = insert_contact(&scene.pool, stranger.workspace_id(), "Bia Inventada").await;
    insert_deal(&scene.pool, &[&other]).await;
    let foreign_stage: Uuid = sqlx::query_scalar(
        "SELECT id FROM customers.stages WHERE workspace_id = $1 AND kind = 'new'",
    )
    .bind(stranger.workspace_id())
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    let body = json!({ "version": 2, "stage_id": foreign_stage, "reason": "a" });
    let (status, answer) = scene.post(&scene.broker, "reopen", body).await;
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &json!("stage_id"))
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_buyer_who_loses_data_during_the_closing_stops_it(pool: PgPool) {
    let scene = scene(pool).await;
    let mut edit = scene.pool.begin().await.unwrap();
    sqlx::query("UPDATE customers.contacts SET rg = NULL, version = version + 1 WHERE id = $1")
        .bind(scene.ana.id())
        .execute(&mut *edit)
        .await
        .unwrap();
    let closing = scene.post(&scene.broker, "close", agreed(1));
    let commit = async {
        let waiting = "SELECT count(*) FROM pg_stat_activity \
                       WHERE datname = current_database() AND wait_event_type = 'Lock'";
        for _ in 0..1_000 {
            let blocked: i64 = sqlx::query_scalar(waiting)
                .fetch_one(&scene.pool)
                .await
                .unwrap();
            if blocked > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        edit.commit().await.unwrap();
    };
    let ((status, answer), ()) = tokio::join!(closing, commit);
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict"))
    );
    assert!(scene.published("deal.closed").await.is_empty());
    let (status, answer) = scene.post(&scene.broker, "close", agreed(1)).await;
    assert_eq!(status, 422);
    assert_eq!(
        answer["error"]["missing"]["contacts"][0]["fields"],
        json!(["rg"])
    );
}
