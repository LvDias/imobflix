use std::collections::BTreeSet;

use axum::Extension;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use shared_kernel::{Channel, Storage, clock};
use sqlx::PgPool;
use time::{Date, Duration};
use tower::ServiceExt;

use super::*;
use crate::application::usecases::property::{MANAGE, READ};
use crate::enterprise::entities::Authorization;
use crate::infra::http::photo::tests::Api;

const DOCUMENTS: &str = "customer:document";
const CUSTOMERS: &str = "customer:read";
const PDF: &[u8] = b"%PDF-1.7 inventado";
const WHOLE: [&str; 5] = [READ, WRITE, MANAGE, DOCUMENTS, CUSTOMERS];

fn today() -> Date {
    clock::business_date(clock::now())
}

fn in_days(days: i64) -> String {
    (today() + Duration::days(days)).to_string()
}

struct Scene {
    api: Api,
    owner: Actor,
    rui: Uuid,
    lia: Uuid,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let account = api.ana.workspace_id();
        let owner = api.person(account, &WHOLE);
        let [rui, lia] = ["Rui Inventado", "Lia Vizinha"].map(|name| api.owners.add(account, name));
        let scene = Self {
            api,
            owner,
            rui,
            lia,
        };
        scene.set_owners(&[rui, lia]).await;
        scene
    }

    async fn set_owners(&self, ids: &[Uuid]) {
        let version: i64 = sqlx::query_scalar("SELECT version FROM properties.properties")
            .fetch_one(&self.api.pool)
            .await
            .unwrap();
        let uri = format!("{}/owners", self.api.property);
        let body = json!({ "version": version, "contact_ids": ids });
        let set = self.api.json(&self.owner, "PUT", &uri, body).await;
        assert_eq!(set.0, 200, "{}", set.1);
    }

    fn terms(&self, changes: Value) -> Value {
        let mut terms = json!({ "purpose": "sale", "signer_ids": [self.rui],
            "given_to": "Imobiliária Inventada", "is_exclusive": false,
            "starts_on": in_days(-10), "has_no_end": true });
        let changes = changes.as_object().unwrap().clone();
        terms.as_object_mut().unwrap().extend(changes);
        terms
    }

    fn uri(&self, rest: &str) -> String {
        format!("{}/authorizations{rest}", self.api.property)
    }

    async fn send(
        &self,
        who: &Actor,
        action_id: Uuid,
        terms: Value,
        file: Option<&[u8]>,
    ) -> (u16, Value) {
        let mut form =
            format!("--limit\r\ncontent-disposition: form-data; name=\"terms\"\r\n\r\n{terms}\r\n")
                .into_bytes();
        if let Some(file) = file {
            form.extend(
                b"--limit\r\ncontent-disposition: form-data; name=\"file\"; filename=\"assinada inventada.pdf\"\r\n\r\n",
            );
            form.extend(file);
            form.extend(b"\r\n");
        }
        form.extend(b"--limit--\r\n");
        let request = Request::builder()
            .method("POST")
            .uri(self.uri(&format!("?action_id={action_id}")))
            .header("content-type", "multipart/form-data; boundary=limit")
            .body(Body::from(form))
            .unwrap();
        self.answer(who, request).await
    }

    async fn answer(&self, who: &Actor, request: Request) -> (u16, Value) {
        let router = self.api.router.clone().layer(Extension(who.clone()));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    async fn given(&self, changes: Value, file: Option<&[u8]>) -> Value {
        let terms = self.terms(changes);
        let (status, saved) = self.send(&self.owner, Uuid::now_v7(), terms, file).await;
        assert_eq!(status, 201, "{saved}");
        saved["data"].clone()
    }

    async fn send_file(&self, who: &Actor, one: &Value, query: &str) -> (u16, Value) {
        let id = one["id"].as_str().unwrap();
        let version = &one["version"];
        let request = Request::builder()
            .method("POST")
            .uri(self.uri(&format!("/{id}/file?version={version}{query}")))
            .header("x-file-name", "nova%20inventada.pdf")
            .body(Body::from(PDF))
            .unwrap();
        self.answer(who, request).await
    }

    async fn list(&self) -> Vec<Value> {
        let (status, listed) = self
            .api
            .call(&self.owner, "GET", &self.uri(""), vec![])
            .await;
        assert_eq!(status, 200, "{listed}");
        listed["data"].as_array().unwrap().clone()
    }

    async fn files(&self) -> BTreeSet<String> {
        let account = self.owner.workspace_id();
        let listed = self.api.storage.list(account, Authorization::FOLDER);
        listed.await.unwrap().into_iter().collect()
    }

    async fn put(&self, one: &Value, terms: Value) -> (u16, Value) {
        let uri = self.uri(&format!("/{}", one["id"].as_str().unwrap()));
        let body = json!({ "version": one["version"], "terms": terms });
        self.api.json(&self.owner, "PUT", &uri, body).await
    }

    async fn end(&self, one: &Value, last_day: &str) -> (u16, Value) {
        let uri = self.uri(&format!("/{}/ending", one["id"].as_str().unwrap()));
        let body = json!({ "version": one["version"], "last_day": last_day });
        self.api.json(&self.owner, "POST", &uri, body).await
    }
}

fn field(answer: &(u16, Value)) -> (u16, &str) {
    let field = answer.1["error"]["field"].as_str();
    (answer.0, field.unwrap_or_default())
}

#[sqlx::test(migrations = false)]
async fn everything_that_was_agreed_comes_back_with_the_file(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let changes = json!({ "signer_ids": [scene.rui, scene.lia], "is_exclusive": true,
        "exclusive_until": in_days(20), "has_no_end": false, "ends_on": in_days(60),
        "fee_percentage": "2.60" });
    let saved = scene.given(changes, Some(PDF)).await;
    let names = saved["signers"].as_array().unwrap().iter();
    let names: Vec<_> = names.map(|signer| &signer["name"]).collect();
    assert_eq!(names, ["Lia Vizinha", "Rui Inventado"]);
    for (field, expected) in [
        ("standing", json!("in_force")),
        ("is_changeable", json!(true)),
        ("purpose", json!("sale")),
        ("removed_signers", json!(0)),
        ("given_to", json!("Imobiliária Inventada")),
        ("is_exclusive", json!(true)),
        ("exclusive_until", json!(in_days(20))),
        ("starts_on", json!(in_days(-10))),
        ("ends_on", json!(in_days(60))),
        ("ended_on", Value::Null),
        ("fee_cents", Value::Null),
        ("fee_percentage", json!("2.6")),
    ] {
        assert_eq!(saved[field], expected, "{field}");
    }
    assert_eq!(saved["file"]["file_name"], "assinada inventada.pdf");
    assert_eq!(saved["file"]["size_bytes"], PDF.len());
    assert_eq!(scene.list().await, std::slice::from_ref(&saved));
    assert_eq!(scene.files().await.len(), 1);

    let uri = scene.uri(&format!("/{}/file/reveals", saved["id"].as_str().unwrap()));
    let opened = scene.api.call(&scene.owner, "POST", &uri, vec![]).await;
    let url = opened.1["data"]["url"].as_str().unwrap();
    assert!(url.ends_with("expires_in=120"));
    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload->>'entity' = 'property_authorization' \
         ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let actions: Vec<_> = audits.iter().map(|audit| &audit["action"]).collect();
    assert_eq!(actions, ["created", "revealed"]);
    let audits = format!("{audits:?}");
    for out in ["nventad", &scene.rui.to_string()] {
        assert!(!audits.contains(out), "{out}");
    }
}

#[sqlx::test(migrations = false)]
async fn what_is_refused_saves_neither_the_data_nor_the_file(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let former = scene.api.owners.add(scene.owner.workspace_id(), "Bia");
    let elsewhere = scene.api.owners.add(Uuid::now_v7(), "Outra Conta");
    for (changes, expected) in [
        (json!({ "has_no_end": false }), "ends_on"),
        (json!({ "ends_on": in_days(9) }), "ends_on"),
        (
            json!({ "has_no_end": false, "ends_on": in_days(-11) }),
            "ends_on",
        ),
        (json!({ "starts_on": "31/12/2026" }), "starts_on"),
        (json!({ "given_to": " " }), "given_to"),
        (json!({ "purpose": "rent" }), "purpose"),
        (json!({ "purpose": "sale_and_rent" }), "purpose"),
        (json!({ "signer_ids": [] }), "signer_ids"),
        (json!({ "signer_ids": [former] }), "signer_ids"),
        (json!({ "signer_ids": [elsewhere] }), "signer_ids"),
        (json!({ "exclusive_until": in_days(1) }), "exclusive_until"),
        (json!({ "fee_cents": 1, "fee_percentage": "1" }), "fee"),
        (json!({ "fee_percentage": "101" }), "fee"),
    ] {
        let terms = scene.terms(changes.clone());
        let refused = scene.send(&scene.owner, Uuid::now_v7(), terms, Some(PDF));
        assert_eq!(field(&refused.await), (422, expected), "{changes}");
    }
    let terms = scene.terms(json!({}));
    let page = Some(b"<html>".as_slice());
    let refused = scene.send(&scene.owner, Uuid::now_v7(), terms, page).await;
    assert_eq!(field(&refused), (422, "file"));

    scene.set_owners(&[]).await;
    let terms = scene.terms(json!({}));
    let refused = scene.send(&scene.owner, Uuid::now_v7(), terms, Some(PDF));
    let refused = refused.await;
    assert_eq!(field(&refused), (422, "signer_ids"));
    let message = refused.1["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("Adicione um proprietário"), "{message}");
    assert!(scene.list().await.is_empty());
    assert!(scene.files().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn repeating_the_key_gives_one_authorization_and_one_file(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let key = Uuid::now_v7();
    let send = || scene.send(&scene.owner, key, scene.terms(json!({})), Some(PDF));
    let (one, other) = tokio::join!(send(), send());
    let again = send().await;
    assert_eq!((one.0, other.0, again.0), (201, 201, 201));
    assert_eq!(one.1["data"]["id"], other.1["data"]["id"]);
    assert_eq!(one.1, again.1);
    assert_eq!(scene.list().await.len(), 1);
    assert_eq!(scene.files().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_correction_keeps_who_when_and_the_names_of_the_fields_only(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let first = scene.given(json!({}), None).await;
    let changes = json!({ "given_to": "Corretora Inventada", "fee_cents": 500_000,
        "signer_ids": [scene.rui, scene.lia] });
    let corrected = scene.put(&first, scene.terms(changes.clone())).await;
    assert_eq!(corrected.0, 200, "{}", corrected.1);
    let corrected = corrected.1["data"].clone();
    assert_eq!(corrected["fee_cents"], 500_000);
    assert_eq!(corrected["signers"].as_array().unwrap().len(), 2);
    assert_eq!(corrected["version"], 2);

    let old = scene.put(&first, scene.terms(json!({}))).await;
    assert_eq!((old.0, &old.1["error"]["code"]), (409, &json!("conflict")));
    let same = scene.put(&corrected, scene.terms(changes.clone())).await;
    assert_eq!((same.0, &same.1["data"]["version"]), (200, &json!(2)));

    // Who gave it stays after leaving the property, and nobody else who does not own it comes in.
    scene.set_owners(&[scene.lia]).await;
    let mut kept = changes.clone();
    kept["given_to"] = json!("Imobiliária Inventada");
    let kept = scene.put(&corrected, scene.terms(kept)).await;
    assert_eq!(kept.0, 200, "{}", kept.1);
    let only_lia = scene.terms(json!({ "signer_ids": [scene.lia] }));
    let only_lia = scene.put(&kept.1["data"], only_lia).await;
    assert_eq!(only_lia.0, 200);
    let back = scene.put(&only_lia.1["data"], scene.terms(json!({}))).await;
    assert_eq!(field(&back), (422, "signer_ids"));

    let id = first["id"].as_str().unwrap();
    let uri = scene.uri(&format!("/{id}/changes?per_page=2&page=2"));
    let (_, history) = scene.api.call(&scene.owner, "GET", &uri, vec![]).await;
    assert_eq!(history["meta"]["total"], 4);
    let line = &history["data"][0];
    assert_eq!(line["kind"], "corrected");
    assert_eq!(line["fields"], json!(["signers", "given_to", "fee"]));
    assert_eq!(line["changed_by"]["name"], "Pessoa Inventada");
    assert_eq!(history["data"][1]["kind"], "registered");
    assert!(!history.to_string().contains("Corretora"));
}

#[sqlx::test(migrations = false)]
async fn replacing_the_file_asks_first_and_erases_the_old_one(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let one = scene.given(json!({}), None).await;
    let sent = scene.send_file(&scene.owner, &one, "").await;
    assert_eq!(sent.0, 200, "{}", sent.1);
    let sent = sent.1["data"].clone();
    assert_eq!(sent["file"]["file_name"], "nova inventada.pdf");
    let first = scene.files().await;

    let refused = scene.send_file(&scene.owner, &sent, "").await;
    assert_eq!(field(&refused), (422, "replaces_file"));
    let old = scene
        .send_file(&scene.owner, &one, "&replaces_file=true")
        .await;
    assert_eq!(old.0, 409);
    assert_eq!(scene.files().await, first);
    let replace = || scene.send_file(&scene.owner, &sent, "&replaces_file=true");
    let (a, b) = tokio::join!(replace(), replace());
    let mut answers = [a.0, b.0];
    answers.sort_unstable();
    assert_eq!(answers, [200, 409]);
    let second = scene.files().await;
    assert!(second.len() == 1 && second.is_disjoint(&first));

    let uri = scene.uri(&format!("/{}/changes", one["id"].as_str().unwrap()));
    let (_, history) = scene.api.call(&scene.owner, "GET", &uri, vec![]).await;
    let kinds = history["data"].as_array().unwrap().iter();
    let kinds: Vec<_> = kinds.map(|line| &line["kind"]).collect();
    assert_eq!(kinds, ["file_replaced", "file_sent", "registered"]);
}

#[sqlx::test(migrations = false)]
async fn a_new_one_takes_the_place_of_the_current_from_its_start(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let first = scene.given(json!({}), Some(PDF)).await;
    let next = json!({ "starts_on": in_days(5) });
    scene.given(next, None).await;
    let standings = |listed: Vec<Value>| -> Vec<(Value, Value)> {
        let shown = |one: &Value| (one["standing"].clone(), one["is_changeable"].clone());
        listed.iter().map(shown).collect()
    };
    assert_eq!(
        standings(scene.list().await),
        [
            (json!("scheduled"), json!(true)),
            (json!("in_force"), json!(true))
        ]
    );
    let soon = json!({ "starts_on": in_days(-1), "has_no_end": false, "ends_on": in_days(0) });
    scene.given(soon, None).await;
    let shown = standings(scene.list().await);
    assert_eq!(shown[1], (json!("expiring"), json!(true)));
    assert_eq!(shown[2], (json!("replaced"), json!(false)));
    let refused = [
        scene.put(&first, scene.terms(json!({}))).await,
        scene.end(&first, &in_days(0)).await,
    ];
    for refused in refused {
        assert_eq!(
            (refused.0, &refused.1["error"]["code"]),
            (409, &json!("refused"))
        );
    }

    // The signed file is still taken, the first one too.
    let before = scene.files().await;
    let replace = scene.send_file(&scene.owner, &first, "&replaces_file=true");
    let (status, replaced) = replace.await;
    assert_eq!(
        (status, &replaced["data"]["is_changeable"]),
        (200, &json!(false))
    );
    let after = scene.files().await;
    assert!(after.len() == 1 && after.is_disjoint(&before));
    let without_file = scene
        .given(json!({ "starts_on": in_days(-20) }), None)
        .await;
    assert_eq!(without_file["is_changeable"], false);
    let sent = scene.send_file(&scene.owner, &without_file, "").await;
    assert_eq!((sent.0, scene.files().await.len()), (200, 2));
}

#[sqlx::test(migrations = false)]
async fn one_that_has_not_started_is_corrected_and_not_ended(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let one = scene.given(json!({ "starts_on": in_days(5) }), None).await;
    let refused = scene.end(&one, &in_days(6)).await;
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("refused"))
    );
    assert_eq!(scene.list().await, [one]);
}

#[sqlx::test(migrations = false)]
async fn one_without_an_end_lasts_until_it_is_ended_by_hand(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let one = scene.given(json!({}), Some(PDF)).await;
    let refused = scene.end(&one, &in_days(-11)).await;
    assert_eq!(field(&refused), (422, "last_day"));
    let ended = scene.end(&one, &in_days(0)).await.1["data"].clone();
    assert_eq!(ended["standing"], "in_force");
    let ended = scene.end(&ended, &in_days(-1)).await.1["data"].clone();
    assert_eq!(
        (&ended["standing"], &ended["ended_on"], &ended["ends_on"]),
        (&json!("ended"), &json!(in_days(-1)), &Value::Null)
    );
    assert!(ended["file"].is_object());
    assert_eq!(scene.files().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn who_only_reads_properties_knows_the_situation_and_nothing_else(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let changes = json!({ "is_exclusive": true, "exclusive_until": in_days(3),
        "has_no_end": false, "ends_on": in_days(30), "fee_cents": 1 });
    let one = scene.given(changes, Some(PDF)).await;
    let id = one["id"].as_str().unwrap();
    let account = scene.owner.workspace_id();
    let reader = scene.api.person(account, &[READ, CUSTOMERS]);
    let uri = scene.uri("/situation");
    let (status, seen) = scene.api.call(&reader, "GET", &uri, vec![]).await;
    assert_eq!(status, 200);
    let expected = json!({ "data": [{ "purpose": "sale", "standing": "expiring",
        "starts_on": in_days(-10), "last_day": in_days(30) }] });
    assert_eq!(seen, expected);

    let chat = {
        let permissions = WHOLE.map(String::from).to_vec();
        Actor::new(scene.owner.user_id(), account, permissions, Channel::Mcp)
    };
    let stranger = scene.api.person(Uuid::now_v7(), &WHOLE);
    let of = |permissions| scene.api.person(account, permissions);
    for (who, sees, changes, situation) in [
        (reader, 403, 403, 200),
        (of(&[READ, DOCUMENTS, CUSTOMERS]), 200, 403, 200),
        (of(&[READ, WRITE, MANAGE, CUSTOMERS]), 403, 403, 200),
        (of(&[WRITE, DOCUMENTS]), 403, 403, 403),
        (chat, 403, 403, 200),
        (stranger, 404, 404, 404),
    ] {
        let read = async |method: &str, rest: String| {
            let uri = scene.uri(&rest);
            scene.api.call(&who, method, &uri, vec![]).await.0
        };
        let seen = [
            read("GET", String::new()).await,
            read("GET", format!("/{id}/changes")).await,
            read("POST", format!("/{id}/file/reveals")).await,
        ];
        assert_eq!(seen, [sees; 3]);
        assert_eq!(read("GET", "/situation".into()).await, situation);
        let terms = scene.terms(json!({}));
        let correction = json!({ "version": 1, "terms": terms });
        let ending = json!({ "version": 1, "last_day": in_days(0) });
        let write = async |method: &str, rest: String, body| {
            let uri = scene.uri(&rest);
            scene.api.json(&who, method, &uri, body).await.0
        };
        let registered = scene.send(&who, Uuid::now_v7(), terms.clone(), None).await;
        assert_eq!(registered.0, changes);
        let changed = [
            write("PUT", format!("/{id}"), correction).await,
            write("POST", format!("/{id}/ending"), ending).await,
            scene.send_file(&who, &one, "&replaces_file=true").await.0,
        ];
        assert_eq!(changed, [changes; 3]);
    }
    assert_eq!(scene.list().await, [one]);
}

#[sqlx::test(migrations = false)]
async fn a_removed_property_takes_no_authorization(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let one = scene.given(json!({}), None).await;
    scene.api.set_removed(true).await;
    let terms = scene.terms(json!({}));
    let refused = scene.send(&scene.owner, Uuid::now_v7(), terms, Some(PDF));
    assert_eq!(refused.await.0, 404);
    assert_eq!(scene.send_file(&scene.owner, &one, "").await.0, 404);
    let uri = scene.uri("/situation");
    let hidden = scene.api.call(&scene.owner, "GET", &uri, vec![]).await;
    assert_eq!(hidden.0, 404);
    assert!(scene.files().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_filter_and_the_notices_say_the_same_as_the_situation(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let api = &scene.api;
    let ends = |days: i64| json!({ "has_no_end": false, "ends_on": in_days(days) });
    let filters = async || {
        let mut found = Vec::new();
        for filter in ["in_force", "expiring", "missing"] {
            let uri = format!("/properties?authorization={filter}");
            let (status, listed) = api.call(&scene.owner, "GET", &uri, vec![]).await;
            assert_eq!(status, 200, "{listed}");
            if listed["meta"]["total"] == 1 {
                found.push(filter);
            }
        }
        found
    };
    let notices = async || {
        let uri = "/properties/authorization-notices";
        let (status, listed) = api.call(&scene.owner, "GET", uri, vec![]).await;
        assert_eq!(status, 200, "{listed}");
        assert_eq!(
            listed["meta"]["total"],
            listed["data"].as_array().unwrap().len()
        );
        let shown = |one: &Value| (one["has_ended"] == true, one["is_urgent"] == true);
        let listed = listed["data"].as_array().unwrap().iter().map(shown);
        listed.collect::<Vec<_>>()
    };
    assert_eq!(filters().await, ["missing"]);
    scene.given(json!({ "starts_on": in_days(1) }), None).await;
    assert_eq!(
        (filters().await, notices().await),
        (vec!["missing"], vec![])
    );

    for (days, expected, notice) in [
        (31, vec!["in_force"], None),
        (30, vec!["in_force", "expiring"], Some((false, false))),
        (8, vec!["in_force", "expiring"], Some((false, false))),
        (7, vec!["in_force", "expiring"], Some((false, true))),
        (0, vec!["in_force", "expiring"], Some((false, true))),
        (-1, vec!["expiring"], Some((true, true))),
    ] {
        // The last to start: each one takes the place of the one before it.
        let one = scene.given(ends(days), None).await;
        let notice: Vec<_> = notice.into_iter().collect();
        assert_eq!(
            (filters().await, notices().await),
            (expected, notice),
            "{days}"
        );
        let uri = scene.uri("/situation");
        let (_, seen) = api.call(&scene.owner, "GET", &uri, vec![]).await;
        assert_eq!(seen["data"][0]["last_day"], one["ends_on"]);
    }

    for (change, count) in [
        ("UPDATE properties.properties SET status = 'sold'", 0),
        ("UPDATE properties.properties SET status = 'off_market'", 0),
        ("UPDATE properties.properties SET status = 'reserved'", 1),
    ] {
        api.run(change).await;
        assert_eq!(notices().await.len(), count, "{change}");
    }
    let one = scene.given(ends(20), None).await;
    let ended = scene.end(&one, &in_days(0)).await;
    assert_eq!(
        (filters().await, notices().await),
        (vec!["in_force"], vec![])
    );
    assert_eq!(scene.end(&ended.1["data"], &in_days(-1)).await.0, 200);
    assert_eq!(
        (filters().await, notices().await),
        (vec!["missing"], vec![])
    );
    scene.given(json!({}), None).await;
    assert_eq!(
        (filters().await, notices().await),
        (vec!["in_force"], vec![])
    );

    let stranger = api.person(Uuid::now_v7(), &WHOLE);
    let finance = api.person(scene.owner.workspace_id(), &[DOCUMENTS, CUSTOMERS]);
    let uri = "/properties/authorization-notices";
    let (_, theirs) = api.call(&stranger, "GET", uri, vec![]).await;
    assert_eq!(theirs["meta"]["total"], 0);
    assert_eq!(api.call(&finance, "GET", uri, vec![]).await.0, 403);
}

#[sqlx::test(migrations = false)]
async fn a_property_for_sale_and_rent_is_found_by_either_and_told_once(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let api = &scene.api;
    api.run("UPDATE properties.properties SET purpose = 'sale_and_rent'")
        .await;
    let both = json!({ "purpose": "sale_and_rent", "has_no_end": false, "ends_on": in_days(3) });
    scene.given(both, None).await;
    let uri = "/properties/authorization-notices";
    let told = async || api.call(&scene.owner, "GET", uri, vec![]).await.1["data"].clone();
    let first = told().await;
    assert_eq!(first.as_array().unwrap().len(), 1);
    assert_eq!(first[0]["purposes"], json!(["sale", "rent"]));
    assert!(!first.to_string().contains("nventad"));

    let rent = json!({ "purpose": "rent", "starts_on": in_days(-1) });
    scene.given(rent, None).await;
    assert_eq!(told().await[0]["purposes"], json!(["sale"]));
    let found = async |query: &str| {
        let uri = format!("/properties?authorization={query}");
        let listed = api.call(&scene.owner, "GET", &uri, vec![]).await;
        listed.1["meta"]["total"] == 1
    };
    for (query, expected) in [
        ("in_force", true),
        ("expiring", true),
        ("missing", false),
        ("expiring&purpose=sale", true),
        ("expiring&purpose=rent", false),
    ] {
        assert_eq!(found(query).await, expected, "{query}");
    }
}
