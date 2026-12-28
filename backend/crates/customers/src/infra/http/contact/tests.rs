use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, InMemoryStorage};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::fakes::{InMemoryLimits, InMemoryMemberDirectory};
use crate::context::CustomersContext;
use crate::test_support::{actor, encryption};

const BROKER: &[&str] = &["customer:read", "customer:write", "customer:document"];
const ASSISTANT: &[&str] = &["customer:read", "customer:write"];
const AMBIGUOUS: &str = "62999989970";

async fn app(pool: &PgPool) -> Router {
    shared_kernel::migrate(pool).await.unwrap();
    super::router(&CustomersContext {
        property_directory: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        property_lock: Arc::new(
            crate::application::ports::fakes::InMemoryPropertyDirectory::default(),
        ),
        managers: Arc::new(crate::infra::database::TheseManagers::default()),
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(InMemoryMemberDirectory::default()),
        passwords: Arc::new(crate::application::ports::fakes::FakePasswordCheck),
        limits: Arc::new(InMemoryLimits::default()),
        deal_stopped_after_days: 7,
        storage: Arc::new(InMemoryStorage::default()),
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
    })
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

fn full_body() -> Value {
    json!({
        "name": "Ana Inventada",
        "whatsapp": "(62) 90000-0001",
        "email": "ana@example.com",
        "document": { "type": "cpf", "value": "529.982.247-25" },
        "rg": "12.345.67",
        "rg_issuer": "SSP/GO",
        "birth_date": "1985-03-12",
        "marital_status": "stable_union",
        "profession": "Arquiteta",
        "zip_code": "74000-000",
        "street": "Rua das Flores",
        "number": "10",
        "complement": "Casa 2",
        "district": "Centro",
        "city": "Goiânia",
        "state": "go",
        "profiles": ["investor", "buyer"],
        "notes": "Prefere manhã",
        "first_contact_on": "2026-12-01",
        "source": "agency_list",
        "legal_basis": "legitimate_interest",
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn a_contact_is_registered_read_changed_and_removed(pool: PgPool) {
    let app = app(&pool).await;
    let broker = actor(Uuid::now_v7(), BROKER);

    let (status, created) = send(&app, &broker, "POST", "/contacts", full_body()).await;
    assert_eq!(status, 201, "{created}");
    let data = &created["data"];
    let uri = format!("/contacts/{}", data["id"].as_str().unwrap());
    let mut expected = full_body();
    let fields = expected.as_object_mut().unwrap();
    fields.extend(
        json!({
            "id": data["id"],
            "version": 1,
            "contact_type": "person",
            "whatsapp": "+5562900000001",
            "document": { "type": "cpf", "ending": "25" },
            "rg": { "ending": "67" },
            "age": data["age"],
            "zip_code": "74000000",
            "state": "GO",
            "profiles": ["buyer", "investor"],
            "labels": [],
            "external_reference": null,
        })
        .as_object()
        .unwrap()
        .clone(),
    );
    assert_eq!(*data, expected);
    assert!(data["age"].as_i64().unwrap() >= 41);
    assert_eq!(send(&app, &broker, "GET", &uri, json!({})).await.1, created);

    let change = json!({ "version": 1, "notes": null, "rg": "12", "city": "Anápolis" });
    let (status, changed) = send(&app, &broker, "PATCH", &uri, change.clone()).await;
    assert_eq!(status, 200, "{changed}");
    assert_eq!(changed["data"]["version"], 2);
    assert_eq!(changed["data"]["notes"], Value::Null);
    assert_eq!(changed["data"]["rg"], json!({ "ending": null }));
    assert_eq!(changed["data"]["city"], "Anápolis");
    assert_eq!(changed["data"]["street"], "Rua das Flores");
    let (stale, body) = send(&app, &broker, "PATCH", &uri, change).await;
    assert_eq!((stale, &body["error"]["code"]), (409, &json!("conflict")));

    let reveal = json!({ "field": "document" });
    let (status, revealed) = send(&app, &broker, "POST", &format!("{uri}/reveals"), reveal).await;
    assert_eq!(status, 200);
    assert_eq!(revealed, json!({ "data": { "value": "52998224725" } }));

    assert_eq!(send(&app, &broker, "DELETE", &uri, json!({})).await.0, 200);
    assert_eq!(send(&app, &broker, "GET", &uri, json!({})).await.0, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn another_workspace_never_reaches_a_contact(pool: PgPool) {
    let app = app(&pool).await;
    let ana = actor(Uuid::now_v7(), BROKER);
    let bia = actor(Uuid::now_v7(), BROKER);
    let (_, created) = send(&app, &ana, "POST", "/contacts", full_body()).await;
    let uri = format!("/contacts/{}", created["data"]["id"].as_str().unwrap());
    let reveals = format!("{uri}/reveals");

    for (method, uri, body) in [
        ("GET", uri.as_str(), json!({})),
        ("PATCH", &uri, json!({ "version": 1, "name": "Bia" })),
        ("DELETE", &uri, json!({})),
        ("POST", &reveals, json!({ "field": "rg" })),
        ("GET", "/contacts/nope", json!({})),
    ] {
        let (status, _) = send(&app, &bia, method, uri, body).await;
        assert_eq!(status, 404, "{method} {uri}");
    }
    let search = json!({ "document": "52998224725" });
    let person = json!({ "name": "Ana Inventada", "whatsapp": "62900000001" });
    for (method, uri, body) in [
        ("GET", "/contacts", json!({})),
        ("GET", "/contacts/birthdays", json!({})),
        (
            "GET",
            "/contacts/birthdays?from=2026-03-01&to=2026-03-31",
            json!({}),
        ),
        ("POST", "/contacts/searches", search),
        ("POST", "/contacts/matches", person),
    ] {
        let (status, found) = send(&app, &bia, method, uri, body).await;
        assert_eq!((status, &found["data"]), (200, &json!([])), "{uri}");
        if uri != "/contacts/matches" {
            assert_eq!(found["meta"]["total"], 0, "{uri}");
        }
    }
    let (same_document, _) = send(&app, &bia, "POST", "/contacts", full_body()).await;
    assert_eq!(same_document, 201);
}

#[sqlx::test(migrations = "./migrations")]
async fn invalid_fields_answer_422_on_their_name(pool: PgPool) {
    let app = app(&pool).await;
    let broker = actor(Uuid::now_v7(), BROKER);
    let (_, created) = send(&app, &broker, "POST", "/contacts", full_body()).await;
    let uri = format!("/contacts/{}", created["data"]["id"].as_str().unwrap());

    for (field, value) in [
        ("name", json!(" ")),
        ("name", Value::Null),
        ("whatsapp", json!("123")),
        ("whatsapp", Value::Null),
        ("email", json!("ana")),
        ("document", json!({ "type": "cpf", "value": "52998224724" })),
        ("rg", json!("SSP")),
        ("birth_date", json!("12/03/1985")),
        ("birth_date", json!("2999-01-01")),
        ("marital_status", json!("complicated")),
        ("contact_type", Value::Null),
        ("legal_basis", Value::Null),
        ("first_contact_on", Value::Null),
        ("source", json!("site")),
        ("state", json!("XX")),
    ] {
        let mut body = json!({ "version": 1 });
        body[field] = value.clone();
        let (status, answer) = send(&app, &broker, "PATCH", &uri, body).await;
        assert_eq!(status, 422, "{field} {value}");
        assert_eq!(answer["error"]["field"], field, "{value}");
    }
    let empty = json!({});
    let (status, answer) = send(&app, &broker, "POST", "/contacts", empty).await;
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &json!("whatsapp"))
    );
    let (status, answer) = send(&app, &broker, "POST", "/contacts", full_body()).await;
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &json!("document"))
    );
    for body in [
        json!({}),
        json!({ "document": "52998224725", "document_or_whatsapp": AMBIGUOUS }),
    ] {
        let (status, _) = send(&app, &broker, "POST", "/contacts/searches", body).await;
        assert_eq!(status, 422);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_assistant_never_learns_that_an_ambiguous_number_is_a_document(pool: PgPool) {
    let app = app(&pool).await;
    let workspace_id = Uuid::now_v7();
    let broker = actor(workspace_id, BROKER);
    let assistant = actor(workspace_id, ASSISTANT);
    let search = json!({ "document_or_whatsapp": AMBIGUOUS });
    let uri = "/contacts/searches";
    let before = send(&app, &assistant, "POST", uri, search.clone()).await;
    assert_eq!((before.0, &before.1["data"]), (200, &json!([])));

    let document = json!({ "type": "cpf", "value": AMBIGUOUS });
    let person = json!({ "name": "Do Documento", "whatsapp": "62900000001", "document": document });
    let (status, _) = send(&app, &broker, "POST", "/contacts", person.clone()).await;
    assert_eq!(status, 201);

    assert_eq!(
        send(&app, &assistant, "POST", uri, search.clone()).await,
        before
    );
    let (_, found) = send(&app, &broker, "POST", uri, search).await;
    assert_eq!(found["data"][0]["name"], "Do Documento");
    assert!(!found.to_string().contains(AMBIGUOUS));

    let by_document = json!({ "document": AMBIGUOUS });
    let (status, _) = send(&app, &assistant, "POST", uri, by_document).await;
    assert_eq!(status, 403);
    let (status, _) = send(&app, &assistant, "POST", "/contacts", person).await;
    assert_eq!(status, 403);
}

#[sqlx::test(migrations = "./migrations")]
async fn matches_give_their_reasons(pool: PgPool) {
    let app = app(&pool).await;
    let broker = actor(Uuid::now_v7(), BROKER);
    send(&app, &broker, "POST", "/contacts", full_body()).await;
    let person = json!({
        "name": "ANA inventada",
        "whatsapp": "+55 62 90000-0001",
        "email": "ANA@example.com",
    });

    let (status, found) = send(&app, &broker, "POST", "/contacts/matches", person).await;

    assert_eq!(status, 200);
    let found = &found["data"][0];
    assert_eq!(found["reasons"], json!(["whatsapp", "email", "name"]));
    let fields: Vec<&String> = found.as_object().unwrap().keys().collect();
    assert_eq!(fields, ["email", "id", "name", "reasons", "whatsapp"]);
}
