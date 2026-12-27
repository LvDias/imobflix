use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, Response, header};
use axum::response::IntoResponse;
use serde_json::{Value, json};
use shared_kernel::clock;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::repositories::traits::UserRepository;
use crate::context::CreciReviewAccounts;
use crate::enterprise::value_objects::{Device, Role};
use crate::infra::database::PostgresUserRepository;
use crate::infra::http::protect;
use crate::infra::http::session_cookies::session_cookies;
use crate::test_support::{
    context, insert_agency, insert_member, insert_user, insert_workspace, person_events,
    showing_the_active_account, wait_for_a_blocked_query,
};

const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0];
const HEIC: &[u8] = b"\0\0\0\x18ftypheic\0\0\0\0";

struct Client {
    router: Router,
    user_id: Uuid,
    cookie: String,
}

impl Client {
    async fn sign_in(pool: &PgPool, router: &Router, user_id: Uuid) -> Self {
        let context = context(pool.clone());
        let user = PostgresUserRepository::new(pool.clone())
            .find_by_id(user_id)
            .await
            .unwrap()
            .unwrap();
        let now = clock::now();
        let started = context
            .session_starter()
            .start(&user, Device::default(), now)
            .await
            .unwrap();
        let keys = &context.config.access_token_keys;
        let response = session_cookies(keys, &started.session, None, now).into_response();
        let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
        Self {
            router: router.clone(),
            user_id,
            cookie: cookie.split(';').next().unwrap().to_string(),
        }
    }

    async fn response(&self, method: &str, path: &str, body: Body) -> Response<Body> {
        self.response_from("same-origin", method, path, body).await
    }

    async fn response_from(
        &self,
        site: &str,
        method: &str,
        path: &str,
        body: Body,
    ) -> Response<Body> {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, &self.cookie)
            .header("sec-fetch-site", site)
            .body(body)
            .unwrap();
        self.router.clone().oneshot(request).await.unwrap()
    }

    async fn send(&self, method: &str, path: &str, body: impl Into<Body>) -> (u16, Value) {
        let response = self.response(method, path, body.into()).await;
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn get(&self) -> Value {
        let (status, body) = self.send("GET", "/profile", "").await;
        assert_eq!(status, 200);
        body["data"].clone()
    }

    async fn put(&self, path: &str, body: Value) -> (u16, Value) {
        self.send("PUT", path, body.to_string()).await
    }

    async fn reveal(&self, field: &str) -> (u16, Value) {
        let body = json!({ "field": field }).to_string();
        self.send("POST", "/profile/reveals", body).await
    }
}

async fn owner(pool: &PgPool, router: &Router, email: &str, phone: &str, cpf: &str) -> Client {
    let user_id = insert_user(pool, email, phone).await;
    let workspace_id = insert_workspace(pool, cpf).await;
    insert_member(pool, workspace_id, user_id, Role::Owner).await;
    Client::sign_in(pool, router, user_id).await
}

fn protected_router(pool: &PgPool) -> Router {
    let context = context(pool.clone());
    let router = crate::infra::http::router(context.clone());
    showing_the_active_account(protect(router, &context))
}

async fn workspace_of(pool: &PgPool, client: &Client) -> Uuid {
    sqlx::query_scalar("SELECT workspace_id FROM auth.members WHERE user_id = $1")
        .bind(client.user_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn ana_and_bia(pool: &PgPool) -> (Client, Client) {
    shared_kernel::migrate(pool).await.unwrap();
    let router = protected_router(pool);
    (
        owner(
            pool,
            &router,
            "ana@example.com",
            "62900000001",
            "52998224725",
        )
        .await,
        owner(
            pool,
            &router,
            "bia@example.com",
            "62900000002",
            "11144477735",
        )
        .await,
    )
}

fn bank_details(version: i32) -> Value {
    json!({
        "version": version,
        "bank_name": "Banco Inventado",
        "bank_branch": "4321",
        "bank_account": "98765432-1",
        "bank_account_type": "savings",
        "pix_key": { "type": "phone", "value": "(62) 98888-7766" }
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_profile_is_prefilled_and_nothing_is_started(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;

    let profile = ana.get().await;

    assert_eq!(profile["private"]["full_name"], "Pessoa Inventada");
    assert_eq!(
        profile["private"]["document"],
        json!({ "type": "cpf", "ending": "25" })
    );
    assert_eq!(
        profile["missing_publishing_items"],
        json!(["creci", "photo", "address", "service_area"])
    );
    assert_eq!(profile["steps"].as_array().unwrap().len(), 6);
    assert_eq!(
        profile["steps"][0],
        json!({ "step": "identification", "status": "not_started", "version": 0 })
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn every_step_is_kept_and_the_profile_becomes_ready_to_publish(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    for (path, body) in [
        (
            "/profile/identification",
            json!({ "version": 0, "full_name": "Ana Inventada", "professional_name": "Ana Imóveis" }),
        ),
        (
            "/profile/creci",
            json!({ "version": 0, "number": "e-123", "state": "GO", "type": "secondary",
                    "status": "active", "agency": "Imobiliária Inventada", "position": "Corretora" }),
        ),
        (
            "/profile/contact",
            json!({ "version": 0, "zip_code": "74000-000", "street": "Rua Inventada", "number": "S/N",
                    "complement": "", "district": "Centro", "city": "Goiânia", "state": "GO",
                    "phones": ["(62) 3200-0000"], "website": "ana.example.com",
                    "social_links": [{ "network": "Instagram", "address": "@ana" }] }),
        ),
        (
            "/profile/service-area",
            json!({ "version": 0, "cities": ["Goiânia"], "neighborhoods": ["Bueno"], "specialties": ["locação"] }),
        ),
        (
            "/profile/presentation",
            json!({ "version": 0, "presentation": "Olá.\nSou a Ana.", "languages": ["Português"], "experience": "Dez anos" }),
        ),
        ("/profile/bank-details", bank_details(0)),
    ] {
        let (status, body) = ana.put(path, body).await;
        assert_eq!(status, 200, "{path} {body}");
    }
    let (status, _) = ana.send("PUT", "/profile/photo", JPG).await;
    assert_eq!(status, 200);
    let (status, _) = ana.send("PUT", "/profile/creci-card", JPG).await;
    assert_eq!(status, 200);

    let mut profile = ana.get().await;

    let photo_url = profile["public"]["photo_url"].take();
    assert!(photo_url.as_str().unwrap().contains("expires_in=900"));
    assert_eq!(
        profile["public"],
        json!({
            "professional_name": "Ana Imóveis",
            "photo_url": null,
            "creci": { "number": "E-123", "state": "GO", "type": "secondary", "status": "active" },
            "presentation": "Olá.\nSou a Ana.",
            "cities": ["Goiânia"],
            "neighborhoods": ["Bueno"],
            "specialties": ["locação"],
            "languages": ["Português"]
        })
    );
    assert_eq!(
        profile["private"],
        json!({
            "full_name": "Ana Inventada",
            "document": { "type": "cpf", "ending": "25" },
            "has_creci_card": true,
            "agency": "Imobiliária Inventada",
            "position": "Corretora",
            "zip_code": "74000000",
            "street": "Rua Inventada",
            "number": "S/N",
            "complement": null,
            "district": "Centro",
            "city": "Goiânia",
            "state": "GO",
            "phones": ["+556232000000"],
            "website": "https://ana.example.com",
            "social_links": [{ "network": "Instagram", "address": "@ana" }],
            "experience": "Dez anos",
            "bank_name": { "type": null, "ending": null },
            "bank_branch": { "type": null, "ending": null },
            "bank_account": { "type": null, "ending": "21" },
            "bank_account_type": { "type": null, "ending": null },
            "pix_key": { "type": "phone", "ending": "66" }
        })
    );
    assert_eq!(profile["missing_publishing_items"], json!([]));
    for step in profile["steps"].as_array().unwrap() {
        assert_eq!(step["status"], "complete", "{step}");
        assert_eq!(step["version"], 1, "{step}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bank_data_is_encrypted_and_bound_to_its_person_and_column(pool: PgPool) {
    let (ana, bia) = ana_and_bia(&pool).await;
    assert_eq!(
        ana.put("/profile/bank-details", bank_details(0)).await.0,
        200
    );
    assert_eq!(
        bia.put("/profile/bank-details", bank_details(0)).await.0,
        200
    );

    let columns: Vec<Vec<u8>> = sqlx::query_scalar(
        "SELECT unnest(ARRAY[bank_name, bank_branch, bank_account, bank_account_type, pix_key]) \
         FROM auth.broker_profiles",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(columns.len(), 10);
    for plain in [
        "Banco Inventado",
        "4321",
        "98765432-1",
        "savings",
        "+5562988887766",
    ] {
        for column in &columns {
            let mut windows = column.windows(plain.len());
            assert!(!windows.any(|part| part == plain.as_bytes()), "{plain}");
        }
    }
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT pix_key FROM auth.broker_profiles WHERE user_id = $1")
            .bind(ana.user_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let secrets = crate::test_support::secrets();
    let context = format!("broker_profiles.pix_key:{}", ana.user_id);
    assert_eq!(
        secrets.decrypt(&context, &stored).unwrap(),
        "+5562988887766"
    );

    sqlx::query("UPDATE auth.broker_profiles SET pix_key = $2 WHERE user_id = $1")
        .bind(bia.user_id)
        .bind(&stored)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = bia.send("GET", "/profile", "").await;
    assert_eq!(status, 500);
}

#[sqlx::test(migrations = "./migrations")]
async fn revealing_returns_the_value_and_enters_only_the_record_of_the_person(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    ana.put("/profile/bank-details", bank_details(0)).await;
    ana.send("PUT", "/profile/creci-card", JPG).await;

    for (field, value) in [
        ("document", "52998224725"),
        ("bank_name", "Banco Inventado"),
        ("bank_branch", "4321"),
        ("bank_account", "98765432-1"),
        ("bank_account_type", "savings"),
        ("pix_key", "+5562988887766"),
    ] {
        let (status, body) = ana.reveal(field).await;
        assert_eq!((status, &body["data"]["value"]), (200, &json!(value)));
    }
    let (status, body) = ana.reveal("creci_card").await;
    assert_eq!(status, 200);
    let url = body["data"]["value"].as_str().unwrap();
    assert!(url.contains("creci_card-") && url.contains("expires_in=120"));

    let mut expected = vec!["session_started", "bank_details_changed", "profile_changed"];
    expected.extend(["profile_revealed"; 7]);
    assert_eq!(person_events(&pool, ana.user_id).await, expected);
    let published: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(published, 0);
    assert_eq!(ana.reveal("full_name").await.0, 422);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_sessions_saving_the_same_step_give_one_200_and_one_409(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    for version in 0..5 {
        let area = |city: &str| json!({ "version": version, "cities": [city] });

        let (first, second) = tokio::join!(
            ana.put("/profile/service-area", area("Goiânia")),
            ana.put("/profile/service-area", area("Trindade")),
        );

        let mut statuses = [first.0, second.0];
        statuses.sort_unstable();
        assert_eq!(statuses, [200, 409]);
        let winner = if first.0 == 200 { first.1 } else { second.1 };
        let profile = ana.get().await;
        assert_eq!(
            profile["public"]["cities"],
            winner["data"]["public"]["cities"]
        );
        assert_eq!(profile["steps"][3]["version"], version + 1);
    }
    let (status, _) = ana
        .put("/profile/presentation", json!({ "version": 0 }))
        .await;
    assert_eq!(status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_never_reads_or_changes_the_profile_of_another_workspace(pool: PgPool) {
    let (ana, bia) = ana_and_bia(&pool).await;
    ana.put(
        "/profile/identification",
        json!({ "version": 0, "professional_name": "Ana Imóveis" }),
    )
    .await;
    ana.put("/profile/bank-details", bank_details(0)).await;
    ana.send("PUT", "/profile/photo", JPG).await;
    ana.send("PUT", "/profile/creci-card", JPG).await;
    let mut before = ana.get().await;

    let seen = bia.get().await;
    assert_eq!(seen["public"]["professional_name"], Value::Null);
    assert_eq!(seen["public"]["photo_url"], Value::Null);
    assert_eq!(seen["private"]["bank_account"], Value::Null);
    assert_eq!(bia.reveal("bank_account").await.0, 404);
    assert_eq!(bia.reveal("creci_card").await.0, 404);
    assert_eq!(
        bia.reveal("document").await.1["data"]["value"],
        "11144477735"
    );
    bia.put(
        "/profile/identification",
        json!({ "version": 0, "professional_name": "Bia" }),
    )
    .await;
    bia.send("DELETE", "/profile/photo", "").await;
    bia.send("DELETE", "/profile/creci-card", "").await;

    let mut after = ana.get().await;
    for profile in [&mut before, &mut after] {
        assert!(profile["public"]["photo_url"].take().is_string());
    }
    assert_eq!(after, before);
    assert_eq!(ana.reveal("creci_card").await.0, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_colleague_of_the_same_workspace_sees_only_the_own_profile(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    let user_id = insert_user(&pool, "caio@example.com", "62900000003").await;
    let workspace_id = workspace_of(&pool, &ana).await;
    insert_member(&pool, workspace_id, user_id, Role::Assistant).await;
    let caio = Client::sign_in(&pool, &ana.router, user_id).await;
    ana.put("/profile/bank-details", bank_details(0)).await;

    let profile = caio.get().await;

    assert_eq!(profile["private"]["document"], Value::Null);
    assert_eq!(profile["private"]["bank_account"], Value::Null);
    assert_eq!(caio.reveal("document").await.0, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_files_return_422_and_ten_megabytes_pass(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    let mut largest = JPG.to_vec();
    largest.resize(MAX_IMAGE_BYTES, 0);
    let mut too_large = largest.clone();
    too_large.push(0);

    for (path, field) in [
        ("/profile/photo", "photo"),
        ("/profile/creci-card", "creci_card"),
    ] {
        for (bytes, message) in [
            (
                HEIC,
                "Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print.",
            ),
            (
                b"".as_slice(),
                "Este arquivo não é uma imagem JPG, PNG ou WebP.",
            ),
            (
                &too_large,
                "A foto passa de 10 MB. Envie uma versão menor ou um print dela.",
            ),
        ] {
            let (status, body) = ana.send("PUT", path, bytes.to_vec()).await;
            assert_eq!(status, 422);
            assert_eq!(body["error"]["field"], field);
            assert_eq!(body["error"]["message"], message);
        }
    }
    assert_eq!(ana.get().await["public"]["photo_url"], Value::Null);
    let (status, _) = ana.send("PUT", "/profile/photo", largest).await;
    assert_eq!(status, 200);
    let (status, body) = ana.send("DELETE", "/profile/photo", "").await;
    assert_eq!(status, 200);
    assert_eq!(body["data"]["public"]["photo_url"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn invalid_bodies_return_422_on_the_field_and_save_nothing(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    for (path, body, field) in [
        (
            "/profile/identification",
            json!({ "version": 0, "document": { "type": "cpf", "value": "52998224724" } }),
            json!("document"),
        ),
        (
            "/profile/identification",
            json!({ "version": 0, "document": { "type": "rg", "value": "1" } }),
            json!("document"),
        ),
        (
            "/profile/identification",
            json!({ "version": 0, "full_name": "A\u{0}" }),
            json!("full_name"),
        ),
        (
            "/profile/creci",
            json!({ "version": 0, "type": "Pessoa física" }),
            json!("type"),
        ),
        (
            "/profile/contact",
            json!({ "version": 0, "phones": ["1"] }),
            json!("phones[0]"),
        ),
        (
            "/profile/bank-details",
            json!({ "version": 0, "pix_key": { "type": "email", "value": "ana" } }),
            json!("pix_key"),
        ),
        (
            "/profile/service-area",
            json!({ "version": 0, "cities": [1] }),
            json!("cities[0]"),
        ),
        ("/profile/service-area", json!({}), Value::Null),
    ] {
        let (status, response) = ana.put(path, body).await;
        assert_eq!(status, 422, "{path}");
        assert_eq!(response["error"]["field"], field, "{path}");
    }
    for step in ana.get().await["steps"].as_array().unwrap() {
        assert_eq!(step["version"], 0);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn every_route_needs_a_session_a_workspace_and_the_same_origin(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    let user_id = insert_user(&pool, "caio@example.com", "62900000003").await;
    let without_workspace = Client::sign_in(&pool, &ana.router, user_id).await;
    let signed_out = Client {
        router: ana.router.clone(),
        user_id,
        cookie: String::new(),
    };
    for (method, path) in [
        ("GET", "/profile"),
        ("PUT", "/profile/identification"),
        ("PUT", "/profile/creci"),
        ("PUT", "/profile/contact"),
        ("PUT", "/profile/service-area"),
        ("PUT", "/profile/presentation"),
        ("PUT", "/profile/bank-details"),
        ("POST", "/profile/reveals"),
        ("PUT", "/profile/photo"),
        ("DELETE", "/profile/photo"),
        ("PUT", "/profile/creci-card"),
        ("DELETE", "/profile/creci-card"),
        ("POST", "/profile/creci-check-requests"),
    ] {
        for (client, site, status, code) in [
            (&signed_out, "same-origin", 401, "unauthorized"),
            (&without_workspace, "same-origin", 403, "workspace_required"),
            (&ana, "cross-site", 403, "forbidden"),
        ] {
            if method == "GET" && site == "cross-site" {
                continue;
            }
            let response = client
                .response_from(site, method, path, Body::empty())
                .await;
            assert_eq!(response.status().as_u16(), status, "{method} {path}");
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["error"]["code"], code, "{method} {path}");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_document_comes_from_the_individual_account_whichever_is_active(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    let expected = ana.get().await["private"]["document"].clone();
    let second = insert_agency(&pool, "11222333000181").await;
    sqlx::query("UPDATE auth.workspaces SET created_at = '2020-01-01' WHERE id = $1")
        .bind(second)
        .execute(&pool)
        .await
        .unwrap();
    insert_member(&pool, second, ana.user_id, Role::Owner).await;

    for _ in 0..5 {
        assert_eq!(ana.get().await["private"]["document"], expected);
    }
    sqlx::query("UPDATE auth.sessions SET active_workspace_id = $1 WHERE user_id = $2")
        .bind(second)
        .bind(ana.user_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(ana.get().await["private"]["document"], expected);
}

const ASK: &str = "/profile/creci-check-requests";

fn identification() -> Value {
    json!({ "version": 0, "full_name": "Ana Exemplo", "professional_name": "Ana Imóveis",
            "document": { "type": "cpf", "value": "52998224725" } })
}

fn creci() -> Value {
    json!({ "version": 0, "number": "F-0001", "state": "GO", "type": "individual", "status": "active" })
}

async fn ready_to_ask(client: &Client) {
    for (path, body) in [
        ("/profile/identification", identification()),
        ("/profile/creci", creci()),
    ] {
        assert_eq!(client.put(path, body).await.0, 200, "{path}");
    }
    let (status, _) = client.send("PUT", "/profile/creci-card", JPG).await;
    assert_eq!(status, 200);
}

/// From what is saved now.
async fn ask_for_the_check(client: &Client) -> (u16, Value) {
    let steps = client.get().await["steps"].take();
    let body = json!({ "identification_version": steps[0]["version"], "creci_version": steps[1]["version"],
                       "consent_version": 2 });
    client.send("POST", ASK, body.to_string()).await
}

async fn check_of(client: &Client) -> Value {
    client.get().await["creci_check"].take()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_broker_asks_for_the_check_with_nothing_missing_and_once(pool: PgPool) {
    let (ana, bia) = ana_and_bia(&pool).await;
    // The name and the CPF of the sign-up are shown, and were not said here.
    let missing = [
        "full_name",
        "professional_name",
        "document",
        "creci_number",
        "creci_state",
        "creci_type",
        "creci_status",
        "creci_card",
    ];
    let empty = json!({ "state": "not_asked", "is_barred": false, "since": null, "reason": null, "message": null,
                        "missing": missing, "history": [] });
    assert_eq!(check_of(&ana).await, empty);
    let (status, body) = ask_for_the_check(&ana).await;
    let field = &body["error"]["field"];
    assert_eq!((status, field), (422, &json!("full_name")));

    ready_to_ask(&ana).await;
    assert_eq!(check_of(&ana).await["missing"], json!([]));

    for (creci, consent, code) in [(0, 2, "conflict"), (1, 1, "refused")] {
        let old = json!({ "identification_version": 1, "creci_version": creci, "consent_version": consent });
        let (status, body) = ana.send("POST", ASK, old.to_string()).await;
        assert_eq!((status, &body["error"]["code"]), (409, &json!(code)));
    }
    assert_eq!(check_of(&ana).await["state"], "not_asked");

    let (status, body) = ask_for_the_check(&ana).await;
    assert_eq!(status, 200);
    let check = &body["data"]["creci_check"];
    assert_eq!(check["state"], "waiting");
    assert_eq!(check["history"].as_array().unwrap().len(), 1);
    let event = &check["history"][0];
    assert_eq!(event["event"], "asked");
    assert_eq!(event["creci_number"], "F-0001");
    assert_eq!(event["occurred_at"], check["since"]);

    let (status, body) = ask_for_the_check(&ana).await;
    assert_eq!((status, &body["error"]["code"]), (409, &json!("refused")));
    assert_eq!(check_of(&bia).await, empty);
}

#[sqlx::test(migrations = "./migrations")]
async fn what_is_compared_ends_a_check_and_a_request_and_put_back_brings_it_back(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    ready_to_ask(&ana).await;
    ask_for_the_check(&ana).await;

    // Another photo, or none, is not what was asked for.
    for (method, bytes) in [("PUT", JPG), ("DELETE", &b""[..])] {
        let (_, body) = ana.send(method, "/profile/creci-card", bytes).await;
        let state = &body["data"]["creci_check"]["state"];
        assert_eq!(state, "request_changed", "{method}");
    }
    ana.send("PUT", "/profile/creci-card", JPG).await;
    let (_, body) = ask_for_the_check(&ana).await;
    assert_eq!(body["data"]["creci_check"]["state"], "waiting");

    let approved = "UPDATE auth.creci_checks SET asked_at = NULL, card_workspace_id = NULL, card_key = NULL, \
                    decision = 'approved', source = 'council_search', decided_at = now(), \
                    decided_by_user_id = gen_random_uuid(), check_again_on = current_date + 180, version = version + 1";
    sqlx::query(approved).execute(&pool).await.unwrap();
    assert_eq!(check_of(&ana).await["state"], "checked");

    let save = async |path: &str, step: usize, mut body: Value| {
        body["version"] = ana.get().await["steps"][step]["version"].take();
        let (status, body) = ana.put(path, body).await;
        assert_eq!(status, 200, "{body}");
        let check = &body["data"]["creci_check"];
        assert_eq!(check["is_barred"], check["state"] == "data_changed");
        check["state"].clone()
    };
    let another_document = json!({ "type": "cpf", "value": "11144477735" });
    for (step, field, other) in [
        (0, "full_name", json!("Ana Outra")),
        (0, "professional_name", json!("Outra Imóveis")),
        (0, "document", another_document),
        (1, "number", json!("F-0002")),
        (1, "state", json!("SP")),
        (1, "type", json!("secondary")),
    ] {
        let (path, as_it_was) = match step {
            0 => ("/profile/identification", identification()),
            _ => ("/profile/creci", creci()),
        };
        let mut changed = as_it_was.clone();
        changed[field] = other;
        assert_eq!(save(path, step, changed).await, "data_changed", "{field}");
        assert_eq!(save(path, step, as_it_was).await, "checked", "{field}");
    }

    ana.send("DELETE", "/profile/creci-card", "").await;
    ana.put("/profile/bank-details", bank_details(0)).await;
    let mut with_agency = creci();
    with_agency["agency"] = json!("Imobiliária Inventada");
    assert_eq!(save("/profile/creci", 1, with_agency).await, "checked");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refusal_says_why_and_never_who_of_our_team(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    ready_to_ask(&ana).await;
    ask_for_the_check(&ana).await;
    let team = Uuid::now_v7();
    for refused in [
        "UPDATE auth.creci_checks SET asked_at = NULL, card_workspace_id = NULL, card_key = NULL, decision = 'refused', \
         reason = 'other', message = 'A foto é de outra carteira.', decided_at = now(), decided_by_user_id = $1, \
         barred_at = now(), version = version + 1",
        "INSERT INTO auth.creci_check_events (id, user_id, team_user_id, event, creci_number, creci_state, reason, message, \
         session_id, occurred_at) SELECT gen_random_uuid(), user_id, $1, 'refused', creci_number, creci_state, reason, \
         message, $1, now() FROM auth.creci_checks",
    ] {
        sqlx::query(refused)
            .bind(team)
            .execute(&pool)
            .await
            .unwrap();
    }

    let check = check_of(&ana).await;

    assert_eq!(check["state"], "refused");
    assert_eq!(check["is_barred"], true);
    for said in [&check, &check["history"][0]] {
        assert_eq!(said["reason"], "other");
        assert_eq!(said["message"], "A foto é de outra carteira.");
    }
    assert!(!check.to_string().contains(&team.to_string()));

    // Asked again, the reason stays only in the history, and what was off is still off.
    let (_, body) = ask_for_the_check(&ana).await;
    let check = &body["data"]["creci_check"];
    assert_eq!(check["state"], "waiting");
    assert_eq!(check["reason"], Value::Null);
    assert_eq!(check["is_barred"], true);
    assert_eq!(check["history"].as_array().unwrap().len(), 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn out_of_the_review_there_is_no_check_nor_a_way_to_ask(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    let only = |accounts: Option<Uuid>| {
        let mut context = context(pool.clone());
        context.config.creci_review =
            accounts.map(|account| CreciReviewAccounts::Only([account].into()));
        let router = crate::infra::http::router(context.clone());
        Client {
            router: showing_the_active_account(protect(router, &context)),
            user_id: ana.user_id,
            cookie: ana.cookie.clone(),
        }
    };
    let of_another = only(Some(Uuid::now_v7()));
    assert_eq!(check_of(&of_another).await, Value::Null);
    for body in ["not json", "{}"] {
        let (status, body) = of_another.send("POST", ASK, body).await;
        assert_eq!((status, &body["error"]["code"]), (404, &json!("not_found")));
    }

    let off = only(None);
    assert_eq!(check_of(&off).await, Value::Null);
    let response = off.response("POST", ASK, Body::empty()).await;
    assert_eq!(response.status().as_u16(), 404);

    let hers = workspace_of(&pool, &ana).await;
    assert_eq!(check_of(&only(Some(hers))).await["state"], "not_asked");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_review_reaches_a_person_by_any_account_of_theirs(pool: PgPool) {
    let (ana, bia) = ana_and_bia(&pool).await;
    ready_to_ask(&ana).await;
    let hers = workspace_of(&pool, &ana).await;
    let agency = insert_agency(&pool, "11222333000181").await;
    for client in [&ana, &bia] {
        insert_member(&pool, agency, client.user_id, Role::Broker).await;
        sqlx::query("UPDATE auth.sessions SET active_workspace_id = $1 WHERE user_id = $2")
            .bind(agency)
            .bind(client.user_id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let mut context = context(pool.clone());
    context.config.creci_review = Some(CreciReviewAccounts::Only([hers].into()));
    let router = crate::infra::http::router(context.clone());
    let router = showing_the_active_account(protect(router, &context));
    let [ana, bia] = [ana, bia].map(|client| Client {
        router: router.clone(),
        ..client
    });

    // The agency is open, and only the individual account of ana is in the list.
    assert_eq!(ask_for_the_check(&ana).await.0, 200);
    assert_eq!(check_of(&ana).await["state"], "waiting");
    // A colleague in the same agency learns nothing.
    assert_eq!(check_of(&bia).await, Value::Null);
    assert_eq!(bia.send("POST", ASK, "{}").await.0, 404);

    for gone in [
        "UPDATE auth.members SET deleted_at = now() WHERE workspace_id = $1",
        "UPDATE auth.workspaces SET deleted_at = now() WHERE id = $1",
    ] {
        sqlx::query(gone).bind(hers).execute(&pool).await.unwrap();
        assert_eq!(check_of(&ana).await, Value::Null, "{gone}");
        let back = gone.replace("now()", "NULL");
        let back = sqlx::query(sqlx::AssertSqlSafe(back)).bind(hers);
        back.execute(&pool).await.unwrap();
        assert_eq!(check_of(&ana).await["state"], "waiting", "{gone}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn only_what_reaches_our_team_counts_for_the_five_requests_of_a_day(pool: PgPool) {
    let (ana, bia) = ana_and_bia(&pool).await;
    ready_to_ask(&ana).await;
    for turn in 0..5 {
        // Another photo takes the request before it out of the queue.
        ana.send("PUT", "/profile/creci-card", JPG).await;
        if turn == 2 {
            // The profile changes after the count and before the request is stored.
            let mut held = pool.begin().await.unwrap();
            let change = "UPDATE auth.broker_profiles SET creci_version = creci_version + 1";
            sqlx::query(change).execute(&mut *held).await.unwrap();
            let commit = async {
                wait_for_a_blocked_query(&pool).await;
                held.commit().await.unwrap();
            };
            let ((status, body), ()) = tokio::join!(ask_for_the_check(&ana), commit);
            assert_eq!((status, &body["error"]["code"]), (409, &json!("conflict")));
        }
        assert_eq!(ask_for_the_check(&ana).await.0, 200, "{turn}");
    }

    ana.send("PUT", "/profile/creci-card", JPG).await;
    let steps = ana.get().await["steps"].take();
    let body = json!({ "identification_version": steps[0]["version"], "creci_version": steps[1]["version"],
                       "consent_version": 2 });
    let refused = ana.response("POST", ASK, body.to_string().into()).await;
    assert_eq!(refused.status().as_u16(), 429);
    assert!(refused.headers().contains_key(header::RETRY_AFTER));
    assert_eq!(check_of(&ana).await["state"], "request_changed");

    // Each person has their own five.
    ready_to_ask(&bia).await;
    assert_eq!(ask_for_the_check(&bia).await.0, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_error_around_a_request_does_not_change_what_the_person_hears(pool: PgPool) {
    let (ana, _) = ana_and_bia(&pool).await;
    ready_to_ask(&ana).await;

    // The profile changes before the request is stored, and then the count cannot be given back.
    let mut held = pool.begin().await.unwrap();
    let change = "UPDATE auth.broker_profiles SET creci_version = creci_version + 1";
    sqlx::query(change).execute(&mut *held).await.unwrap();
    let commit = async {
        wait_for_a_blocked_query(&pool).await;
        let no_count = "ALTER TABLE auth.rate_limits RENAME TO gone";
        sqlx::query(no_count).execute(&mut *held).await.unwrap();
        held.commit().await.unwrap();
    };
    let ((status, body), ()) = tokio::join!(ask_for_the_check(&ana), commit);
    assert_eq!((status, &body["error"]["code"]), (409, &json!("conflict")));

    // From the moment it is stored, nothing can be read.
    let nothing_after = "ALTER TABLE auth.gone RENAME TO rate_limits; \
        CREATE FUNCTION auth.hide_profiles() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN \
        ALTER TABLE auth.broker_profiles RENAME TO hidden; RETURN NULL; END $$; \
        CREATE TRIGGER hide_profiles AFTER INSERT ON auth.creci_check_events \
        FOR EACH ROW EXECUTE FUNCTION auth.hide_profiles()";
    sqlx::raw_sql(nothing_after).execute(&pool).await.unwrap();
    let (status, body) = ask_for_the_check(&ana).await;
    assert_eq!(status, 200, "{body}");
    let check = &body["data"]["creci_check"];
    assert_eq!(check["state"], "waiting");
    assert_eq!(check["history"][0]["event"], "asked");
}
