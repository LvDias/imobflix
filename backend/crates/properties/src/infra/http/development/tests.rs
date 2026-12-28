use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Encryption, InMemoryStorage};
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;
use crate::application::ports::Member;
use crate::application::ports::fakes::{
    InMemoryFollowedDeals, InMemoryMemberDirectory, InMemoryOwnerDirectory, InMemoryRevealLimit,
};
use crate::application::usecases::property::MANAGE;
use crate::test_support::{DealsOfUnits, NoCustomers, SteadyMembers, actor, ample_space, migrated};

struct Api {
    router: Router,
    members: Arc<InMemoryMemberDirectory>,
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let members = Arc::new(InMemoryMemberDirectory::default());
        let router = crate::developments_router(&PropertiesContext {
            pool: pool.clone(),
            members: members.clone(),
            storage: Arc::new(InMemoryStorage::default()),
            photo_space: ample_space(),
            agency_properties_enabled: false,
            referrals_enabled: false,
            owner_search_enabled: true,
            rental_fees_enabled: false,
            transfer_shares_enabled: false,
            is_delivery_paused: false,
            owners: Arc::new(InMemoryOwnerDirectory::default()),
            followed_deals: Arc::new(InMemoryFollowedDeals::default()),
            owner_lock: Arc::new(NoCustomers),
            member_lock: Arc::new(SteadyMembers),
            reserved_deals: Arc::new(DealsOfUnits::default()),
            reveal_limit: Arc::new(InMemoryRevealLimit::default()),
            encryption: Encryption::from_hex(&"02".repeat(32)).unwrap(),
        });
        Self { router, members }
    }

    fn person(&self, workspace_id: Uuid, name: &str, permissions: &[&str]) -> Actor {
        let actor = actor(workspace_id, permissions);
        let member = Member {
            id: Uuid::now_v7(),
            user_id: actor.user_id(),
            name: name.into(),
        };
        self.members.add(workspace_id, member);
        actor
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: &Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let router = self.router.clone().layer(Extension(who.clone()));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn ok(&self, who: &Actor, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.send(who, method, uri, &body).await;
        assert!((200..300).contains(&status), "{method} {uri} {answer}");
        answer
    }
}

fn six_fields() -> Value {
    json!({
        "action_id": Uuid::now_v7(), "name": "Residencial Inventado",
        "developer_name": "Construtora Exemplo", "category": "apartment",
        "state": "go", "city": "Goiânia", "district": "Setor Bueno",
    })
}

fn plan(name: &str) -> Value {
    json!({ "name": name, "category": "apartment", "private_area": "65.50", "bedrooms": 2,
        "availability": "available" })
}

fn id_of(answer: &Value) -> &str {
    answer["data"]["id"].as_str().unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_development_is_registered_completed_removed_and_restored(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    let body = six_fields();
    let created = api.ok(&ana, "POST", "/developments", body.clone()).await;
    let again = api.ok(&ana, "POST", "/developments", body).await;
    assert_eq!(again, created);
    let data = &created["data"];
    for (field, expected) in [
        ("version", json!(1)),
        ("catalog_version", json!(1)),
        ("state", json!("GO")),
        ("works", Value::Null),
        ("differentials", json!([])),
        ("private_notes", Value::Null),
        ("can_manage", json!(true)),
        ("lowest_price_cents", Value::Null),
        ("has_only_unavailable_plans", json!(false)),
        ("area_range", Value::Null),
        ("price_list", Value::Null),
        ("price_lists_count", json!(0)),
        ("floor_plans", json!([])),
        (
            "missing",
            json!([
                "floor_plans",
                "price_list",
                "registration",
                "works",
                "delivery",
                "address",
                "photos",
                "description"
            ]),
        ),
    ] {
        assert_eq!(data[field], expected, "{field}");
    }
    assert_eq!(data["developer"]["developments_count"], 1);

    let uri = format!("/developments/{}", id_of(&created));
    let complete = json!({
        "version": 1, "works": "planned", "delivery_month": "2020-02",
        "registration_number": "R-1", "differentials": ["Piscina"], "zip_code": "74000-000",
        "number": "10", "description": "Texto", "private_notes": "Nota",
    });
    let saved = api.ok(&ana, "PATCH", &uri, complete).await;
    assert_eq!(saved["data"]["delivery_month"], "2020-02");
    assert_eq!(saved["data"]["is_delivery_overdue"], true);
    let missing = json!(["floor_plans", "price_list", "photos"]);
    assert_eq!(saved["data"]["missing"], missing);
    let cleared = json!({ "version": 2, "delivery_month": null, "differentials": null });
    let cleared = api.ok(&ana, "PATCH", &uri, cleared).await;
    assert_eq!(cleared["data"]["delivery_month"], Value::Null);
    assert_eq!(cleared["data"]["differentials"], json!([]));
    assert_eq!(cleared["data"]["description"], "Texto");
    for (wrong, field) in [
        (
            json!({ "version": 3, "delivery_month": "2028-13" }),
            "delivery_month",
        ),
        (json!({ "version": 3, "state": "XX" }), "state"),
    ] {
        let (status, answer) = api.send(&ana, "PATCH", &uri, &wrong).await;
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }

    let removal = format!("{uri}?version=3");
    api.ok(&ana, "DELETE", &removal, Value::Null).await;
    assert_eq!(api.send(&ana, "GET", &uri, &Value::Null).await.0, 404);
    let removed = api
        .ok(&ana, "GET", "/developments/removed", Value::Null)
        .await;
    assert_eq!(removed["data"][0]["removed_by"]["name"], "Ana Inventada");
    let restoration = format!("{uri}/restoration");
    let restored = api.ok(&ana, "POST", &restoration, Value::Null).await;
    assert_eq!(restored["data"]["version"], 5);

    let history = format!("{uri}/history");
    let history = api.ok(&ana, "GET", &history, Value::Null).await;
    let kinds = history["data"].as_array().unwrap().iter();
    let kinds: Vec<_> = kinds.map(|line| line["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        ["restored", "removed", "updated", "updated", "registered"]
    );
    assert_eq!(history["data"][2]["sections"], json!(["data"]));
    assert!(history["data"][0].get("sections").is_none());
    let recorded = history.to_string();
    assert!(!recorded.contains("Nota") && !recorded.contains("Texto"));
}

#[sqlx::test(migrations = false)]
async fn the_same_name_is_asked_with_the_other_one_and_without_it_in_the_message(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    let first = api.ok(&ana, "POST", "/developments", six_fields()).await;
    let mut second = six_fields();
    let (status, asked) = api.send(&ana, "POST", "/developments", &second).await;
    assert_eq!(
        (status, &asked["error"]["code"]),
        (409, &json!("same_name"))
    );
    assert_eq!(asked["error"]["development"]["id"], first["data"]["id"]);
    let message = asked["error"]["message"].as_str().unwrap();
    assert!(!message.contains("Residencial Inventado"), "{message}");
    second["accepts_same_name"] = json!(true);
    let second = api.ok(&ana, "POST", "/developments", second).await;

    let uri = format!("/developments/{}", id_of(&second));
    let late = json!({ "version": 9, "city": "Anápolis" });
    let (status, late) = api.send(&ana, "PATCH", &uri, &late).await;
    assert_eq!((status, &late["error"]["code"]), (409, &json!("conflict")));
    assert!(late["error"].get("development").is_none());
}

#[sqlx::test(migrations = false)]
async fn a_floor_plan_is_added_changed_checked_and_removed(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    let development = api.ok(&ana, "POST", "/developments", six_fields()).await;
    let uri = format!("/developments/{}", id_of(&development));
    let plans = format!("{uri}/floor-plans");
    let body = json!({ "action_id": Uuid::now_v7(), "floor_plan": plan("2 quartos") });
    let added = api.ok(&ana, "POST", &plans, body.clone()).await;
    assert_eq!(api.ok(&ana, "POST", &plans, body).await, added);
    let data = &added["data"];
    assert_eq!(data["private_area"], "65.5");
    assert_eq!(data["total_area_unit"], "square_meter");
    assert_eq!(
        (&data["price"], &data["photos_count"]),
        (&Value::Null, &json!(0))
    );

    let one = format!("{plans}/{}", id_of(&added));
    let mut wrong = plan("2 quartos");
    wrong["category"] = json!("lot");
    let wrong = json!({ "version": 1, "floor_plan": wrong });
    let (status, answer) = api.send(&ana, "PUT", &one, &wrong).await;
    assert_eq!(status, 422, "{answer}");
    let named = json!({ "version": 1, "floor_plan": plan("2 quartos com suíte") });
    api.ok(&ana, "PUT", &one, named).await;
    let availability = json!({ "version": 2, "availability": "unavailable" });
    let checked = format!("{one}/availability");
    api.ok(&ana, "PUT", &checked, availability.clone()).await;
    let late = api.send(&ana, "PUT", &checked, &availability).await;
    assert_eq!(late.0, 409);

    let shown = api.ok(&ana, "GET", &uri, Value::Null).await;
    assert_eq!(shown["data"]["catalog_version"], 3);
    assert_eq!(
        shown["data"]["floor_plans"][0]["availability"],
        "unavailable"
    );
    let range = json!({ "from": "65.5", "to": "65.5", "unit": "square_meter" });
    assert_eq!(shown["data"]["area_range"], range);
    let listed = api.ok(&ana, "GET", "/developments", Value::Null).await;
    assert_eq!(
        listed["data"][0]["bedrooms_range"],
        json!({ "from": 2, "to": 2 })
    );
    assert_eq!(listed["data"][0]["price_list_state"], Value::Null);

    let removal = format!("{one}?version=3");
    api.ok(&ana, "DELETE", &removal, Value::Null).await;
    let gone = api.send(&ana, "DELETE", &removal, &Value::Null).await;
    assert_eq!(gone.0, 404);
}

#[sqlx::test(migrations = false)]
async fn who_only_reads_gets_no_notes_and_writes_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let account = Uuid::now_v7();
    let ana = api.person(account, "Ana Inventada", &[READ, WRITE, MANAGE]);
    let leo = api.person(account, "Léo Inventado", &[READ]);
    let created = api.ok(&ana, "POST", "/developments", six_fields()).await;
    let uri = format!("/developments/{}", id_of(&created));
    let notes = json!({ "version": 1, "private_notes": "Nota" });
    api.ok(&ana, "PATCH", &uri, notes.clone()).await;
    let shown = api.ok(&leo, "GET", &uri, Value::Null).await;
    assert!(shown["data"].get("private_notes").is_none());
    assert_eq!(shown["data"]["can_manage"], false);

    let developer = created["data"]["developer"]["id"].as_str().unwrap();
    let developer = format!("/developers/{developer}");
    let new_name = json!({ "version": 1, "name": "Exemplo Construções" });
    let removal = format!("{uri}?version=2");
    for (method, uri, body) in [
        ("POST", "/developments", six_fields()),
        ("PATCH", &uri, notes),
        ("DELETE", &removal, Value::Null),
        ("PUT", &developer, new_name.clone()),
        ("GET", "/developments/removed", Value::Null),
    ] {
        let (status, answer) = api.send(&leo, method, uri, &body).await;
        assert_eq!(status, 403, "{method} {uri} {answer}");
    }
    let renamed = api.ok(&ana, "PUT", &developer, new_name).await;
    assert_eq!(renamed["data"]["version"], 2);
    // The record that was open keeps its version.
    let edited = json!({ "version": 2, "description": "Texto" });
    let edited = api.ok(&ana, "PATCH", &uri, edited).await;
    assert_eq!(edited["data"]["developer"]["name"], "Exemplo Construções");
    let mut other = six_fields();
    other["name"] = json!("Outro");
    other["developer_name"] = json!("Outra Exemplo");
    api.ok(&ana, "POST", "/developments", other).await;
    let taken = json!({ "version": 2, "name": "OUTRA exemplo" });
    let (status, taken) = api.send(&ana, "PUT", &developer, &taken).await;
    assert_eq!((status, &taken["error"]["code"]), (409, &json!("refused")));
    assert_eq!(
        taken["error"]["message"],
        "Já existe uma construtora com este nome. Escolha-a na lista."
    );
    let listed = api.ok(&leo, "GET", "/developers?text=construcoes", Value::Null);
    assert_eq!(listed.await["meta"]["total"], 1);
    let places = api
        .ok(&leo, "GET", "/developments/places", Value::Null)
        .await;
    assert_eq!(places["data"][0]["city"], "Goiânia");
}

#[sqlx::test(migrations = false)]
async fn a_price_list_is_saved_corrected_and_removed(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    let development = api.ok(&ana, "POST", "/developments", six_fields()).await;
    let uri = format!("/developments/{}", id_of(&development));
    let body = json!({ "action_id": Uuid::now_v7(), "floor_plan": plan("2 quartos") });
    let plans = format!("{uri}/floor-plans");
    let added = api.ok(&ana, "POST", &plans, body).await;
    let plan_id = id_of(&added);
    let lists = format!("{uri}/price-lists");
    let price = |cents: i64, down: i64| {
        json!([{ "floor_plan_id": plan_id, "price_cents": cents, "down_payment_cents": down,
            "installment_cents": null }])
    };
    let body = |version: i64, starts_on: &str, prices: Value| {
        json!({ "action_id": Uuid::now_v7(), "catalog_version": version,
            "starts_on": starts_on, "ends_on": null, "prices": prices })
    };
    for (starts_on, prices, field) in [
        ("2026-02-30", price(100, 1), "starts_on"),
        (
            "2026-01-01",
            price(100, 101),
            "prices[0].down_payment_cents",
        ),
        ("2026-01-01", json!([]), "prices"),
    ] {
        let wrong = body(2, starts_on, prices);
        let (status, answer) = api.send(&ana, "POST", &lists, &wrong).await;
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }
    let sent = body(2, "2026-01-01", price(59_600_000, 100));
    let saved = api.ok(&ana, "POST", &lists, sent.clone()).await;
    assert_eq!(api.ok(&ana, "POST", &lists, sent).await, saved);
    let data = &saved["data"];
    assert_eq!(data["state"], "in_force");
    assert_eq!(data["catalog_version"], 3);
    assert_eq!(data["saved_by"]["name"], "Ana Inventada");
    assert_eq!(data["prices"][0]["floor_plan_name"], "2 quartos");
    assert_eq!(data["prices"][0]["is_floor_plan_removed"], false);
    let shown = api.ok(&ana, "GET", &uri, Value::Null).await;
    assert_eq!(shown["data"]["lowest_price_cents"], 59_600_000);
    assert_eq!(shown["data"]["price_list"]["starts_on"], "2026-01-01");
    let plan_price = &shown["data"]["floor_plans"][0]["price"];
    assert_eq!(plan_price["down_payment_cents"], 100);

    let one = format!("{lists}/{}", id_of(&saved));
    let mut right = body(3, "2026-01-02", price(60_000_000, 100));
    right["ends_on"] = json!("2026-01-31");
    let right = api.ok(&ana, "PUT", &one, right).await;
    assert_eq!(right["data"]["state"], "expired");
    let changes = format!("{one}/changes");
    let changes = api.ok(&ana, "GET", &changes, Value::Null).await;
    let days = json!({ "starts_on": "2026-01-02", "ends_on": "2026-01-31" });
    assert_eq!(changes["data"][0]["to_days"], days);
    assert_eq!(changes["data"][0]["from"], Value::Null);
    assert_eq!(changes["data"][1]["from"]["price_cents"], 59_600_000);
    assert_eq!(changes["data"][1]["to"]["price_cents"], 60_000_000);
    let notices = "/developments/price-list-notices";
    let notices = api.ok(&ana, "GET", notices, Value::Null).await;
    assert_eq!(notices["data"][0]["state"], "expired");
    assert_eq!(notices["data"][0]["ends_on"], "2026-01-31");

    let waiting = api.ok(&ana, "POST", &lists, body(4, "2999-01-01", price(1, 0)));
    let waiting = waiting.await;
    let listed = api.ok(&ana, "GET", &lists, Value::Null).await;
    assert_eq!(listed["data"][0]["state"], "waiting");
    assert_eq!(listed["data"][0]["can_remove"], true);
    assert_eq!(listed["data"][1]["can_remove"], false);
    assert_eq!(listed["meta"]["total"], 2);
    let removal = format!("{lists}/{}?catalog_version=5", id_of(&waiting));
    api.ok(&ana, "DELETE", &removal, Value::Null).await;
    let refused = format!("{one}?catalog_version=6");
    let (status, refused) = api.send(&ana, "DELETE", &refused, &Value::Null).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    // It waits again, but it had already started.
    let mut later = body(6, "2999-01-01", price(60_000_000, 100));
    later["ends_on"] = Value::Null;
    let later = api.ok(&ana, "PUT", &one, later).await;
    assert_eq!(later["data"]["state"], "waiting");
    assert_eq!(later["data"]["can_remove"], false);
}
