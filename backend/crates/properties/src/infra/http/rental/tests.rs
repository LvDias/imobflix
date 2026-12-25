use serde_json::{Value, json};
use shared_kernel::clock;
use sqlx::PgPool;
use time::Duration;

use super::*;
use crate::infra::http::photo::tests::Api;

const CUSTOMERS: &str = "customer:read";
const DOCUMENTS: &str = "customer:document";
const WHOLE: [&str; 5] = [READ, WRITE, MANAGE, DOCUMENTS, CUSTOMERS];
/// What the role assistant has: it registers properties and does not read documents.
const ASSISTANT: [&str; 3] = [READ, WRITE, CUSTOMERS];

fn in_days(days: i64) -> String {
    (clock::business_date(clock::now()) + Duration::days(days)).to_string()
}

struct Scene {
    api: Api,
    owner: Actor,
    rui: Uuid,
    lia: Uuid,
    /// For rent, and owned by Rui.
    flat: String,
}

fn answer_of(answer: &(u16, Value)) -> (u16, &str) {
    let error = &answer.1["error"];
    let what = error["field"].as_str().or(error["code"].as_str());
    (answer.0, what.unwrap_or_default())
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let account = api.ana.workspace_id();
        let owner = api.person(account, &WHOLE);
        let [rui, lia] = ["Rui Inventado", "Lia Vizinha"].map(|name| api.owners.add(account, name));
        let mut scene = Self {
            api,
            owner,
            rui,
            lia,
            flat: String::new(),
        };
        scene.flat = scene.property("rent", &[rui]).await;
        scene
    }

    async fn property(&self, purpose: &str, owners: &[Uuid]) -> String {
        let body = json!({ "action_id": Uuid::now_v7(), "purpose": purpose,
            "category": "apartment", "state": "GO", "city": "Goiânia", "district": "Setor Bueno" });
        let created = self.call("POST", "/properties", body).await;
        assert_eq!(created.0, 201, "{}", created.1);
        let uri = format!("/properties/{}", created.1["data"]["id"].as_str().unwrap());
        if !owners.is_empty() {
            let set = self.set_owners(&self.owner, &uri, owners).await;
            assert_eq!(set.0, 200, "{}", set.1);
        }
        uri
    }

    async fn call(&self, method: &str, uri: &str, body: Value) -> (u16, Value) {
        self.api.json(&self.owner, method, uri, body).await
    }

    async fn read(&self, who: &Actor, uri: &str) -> Value {
        let (status, body) = self.api.call(who, "GET", uri, vec![]).await;
        assert_eq!(status, 200, "{uri} {body}");
        body
    }

    async fn version(&self, uri: &str) -> i64 {
        let property = self.read(&self.owner, uri).await;
        property["data"]["version"].as_i64().unwrap()
    }

    async fn set_owners(&self, who: &Actor, uri: &str, ids: &[Uuid]) -> (u16, Value) {
        let body = json!({ "version": self.version(uri).await, "contact_ids": ids });
        self.api
            .json(who, "PUT", &format!("{uri}/owners"), body)
            .await
    }

    async fn set_status(&self, uri: &str, status: &str) -> (u16, Value) {
        let body = json!({ "version": self.version(uri).await, "status": status });
        self.call("PUT", &format!("{uri}/status"), body).await
    }

    fn terms(&self, changes: Value) -> Value {
        let mut terms = json!({ "kind": "residential", "landlord_ids": [self.rui],
            "tenant_ids": [self.lia], "starts_on": in_days(-10), "ends_on": in_days(900),
            "rent_cents": 250_000, "due_day": 5 });
        let changes = changes.as_object().unwrap().clone();
        terms.as_object_mut().unwrap().extend(changes);
        terms
    }

    async fn send(&self, who: &Actor, uri: &str, key: Uuid, terms: Value) -> (u16, Value) {
        let body = json!({ "property_version": self.version(uri).await, "terms": terms });
        let uri = format!("{uri}/rentals?action_id={key}");
        self.api.json(who, "POST", &uri, body).await
    }

    async fn register(&self, uri: &str, changes: Value) -> (u16, Value) {
        let terms = self.terms(changes);
        self.send(&self.owner, uri, Uuid::now_v7(), terms).await
    }

    async fn registered(&self, changes: Value) -> Value {
        let (status, saved) = self.register(&self.flat, changes).await;
        assert_eq!(status, 201, "{saved}");
        saved["data"].clone()
    }

    async fn rentals(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM properties.rentals")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn everything_that_was_agreed_comes_back_and_the_property_is_rented(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let guarantor = scene
        .api
        .owners
        .add(scene.owner.workspace_id(), "Caio Fiador");
    let listed = format!("{}/rentals", scene.flat);
    let before = scene.read(&scene.owner, &listed).await;
    assert_eq!(
        (&before["can_register"], &before["data"]),
        (&json!(true), &json!([]))
    );
    let management = json!({ "rent_receiver": "broker", "fee_cents": null,
        "fee_percentage": "10.00", "fee_base": "rent_and_charges", "transfer_day": 10 });
    let saved = scene
        .registered(
            json!({ "guarantor_ids": [guarantor], "guarantee": "guarantor",
            "guarantee_ends_on": in_days(20), "condominium_fee_cents": 48_000,
            "adjustment_index": " IPCA ", "next_adjustment_on": in_days(355),
            "management": management, "brokerage_cents": 250_000 }),
        )
        .await;
    for (field, expected) in [
        ("version", json!(1)),
        ("state", json!("in_force")),
        ("removed_parties", json!(0)),
        ("starts_on", json!(in_days(-10))),
        ("term_started_on", json!(in_days(-10))),
        ("ends_on", json!(in_days(900))),
        ("rent_cents", json!(250_000)),
        ("condominium_fee_cents", json!(48_000)),
        ("property_tax_cents", Value::Null),
        ("due_day", json!(5)),
        ("guarantee", json!("guarantor")),
        ("adjustment_index", json!("IPCA")),
        ("next_adjustment_on", json!(in_days(355))),
        ("last_adjustment", Value::Null),
        ("brokerage_cents", json!(250_000)),
        ("ending", Value::Null),
    ] {
        assert_eq!(saved[field], expected, "{field}");
    }
    assert_eq!(saved["landlords"][0]["name"], "Rui Inventado");
    assert_eq!(saved["tenants"][0]["name"], "Lia Vizinha");
    assert_eq!(saved["guarantors"][0]["contact_id"], json!(guarantor));
    assert_eq!(saved["management"]["terms"]["fee_percentage"], "10");
    assert_eq!(saved["management"]["monthly_fee_cents"], 29_800);
    assert_eq!(saved["management"]["rent_minus_fee_cents"], 220_200);
    assert_eq!(saved["notices"][0]["kind"], "guarantee_end");

    let after = scene.read(&scene.owner, &listed).await;
    assert_eq!(after["data"], json!([saved]));
    assert_eq!(after["can_register"], false);
    let property = scene.read(&scene.owner, &scene.flat).await;
    assert_eq!(property["data"]["status"], "rented");
    assert_eq!(property["data"]["rent_cents"], Value::Null);

    let uri = format!("/properties/rentals-of/{}", scene.lia);
    let mine = scene.read(&scene.owner, &uri).await;
    assert_eq!(mine["data"][0]["rental_id"], saved["id"]);
    assert_eq!(mine["data"][0]["roles"], json!(["tenant"]));
    assert_eq!(mine["meta"]["total"], 1);
    assert!(!mine.to_string().contains("Rui"));

    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload->>'entity' = 'property_rental'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audits.len(), 1);
    let audits = format!("{audits:?}");
    for out in ["Rui", "Lia", "250000", &scene.lia.to_string()] {
        assert!(!audits.contains(out), "{out}");
    }
}

#[sqlx::test(migrations = false)]
async fn what_is_refused_saves_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let elsewhere = scene.api.owners.add(Uuid::now_v7(), "Outra Conta");
    let version = scene.version(&scene.flat).await;
    let percentage = |base: Value| {
        json!({ "management": { "rent_receiver": "broker", "fee_percentage": "10",
            "fee_base": base } })
    };
    for (changes, expected) in [
        (json!({ "ends_on": null }), "ends_on"),
        (json!({ "has_no_end": true }), "ends_on"),
        (json!({ "starts_on": "31/12/2026" }), "starts_on"),
        (json!({ "landlord_ids": [scene.lia] }), "tenant_ids"),
        (
            json!({ "landlord_ids": [scene.lia], "tenant_ids": [scene.rui] }),
            "landlord_ids",
        ),
        (json!({ "tenant_ids": [elsewhere] }), "tenant_ids"),
        (json!({ "tenant_ids": [Uuid::now_v7()] }), "tenant_ids"),
        (json!({ "guarantee": "guarantor" }), "guarantor_ids"),
        (json!({ "rent_cents": 0 }), "rent_cents"),
        (json!({ "due_day": 0 }), "due_day"),
        (percentage(Value::Null), "fee_base"),
        (percentage(json!("rent_and_charges")), "fee_base"),
        (
            json!({ "management": { "rent_receiver": "landlord", "transfer_day": 5 } }),
            "transfer_day",
        ),
        (
            json!({ "management": { "rent_receiver": "broker", "fee_cents": 1,
                "fee_percentage": "1", "fee_base": "rent" } }),
            "fee",
        ),
        (
            json!({ "kind": "vacation", "starts_on": in_days(0), "ends_on": in_days(90) }),
            "ends_on",
        ),
        (
            json!({ "kind": "vacation", "ends_on": null, "has_no_end": true }),
            "ends_on",
        ),
    ] {
        let refused = scene.register(&scene.flat, changes.clone()).await;
        assert_eq!(answer_of(&refused), (422, expected), "{changes}");
    }
    let for_sale = scene.property("sale", &[scene.rui]).await;
    let refused = scene.register(&for_sale, json!({})).await;
    assert_eq!(answer_of(&refused), (409, "refused"));

    let stale = json!({ "property_version": version - 1, "terms": scene.terms(json!({})) });
    let uri = format!("{}/rentals?action_id={}", scene.flat, Uuid::now_v7());
    let refused = scene.call("POST", &uri, stale).await;
    assert_eq!(answer_of(&refused), (409, "conflict"));

    assert_eq!(scene.rentals().await, 0);
    assert_eq!(scene.version(&scene.flat).await, version);
    let vacation = json!({ "kind": "vacation", "starts_on": in_days(0), "ends_on": in_days(89) });
    scene.registered(vacation).await;
}

#[sqlx::test(migrations = false)]
async fn a_key_is_of_one_rental_of_one_person_in_one_property(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let key = Uuid::now_v7();
    let terms = || scene.terms(json!({}));
    let first = scene.send(&scene.owner, &scene.flat, key, terms()).await;
    let again = scene.send(&scene.owner, &scene.flat, key, terms()).await;
    assert_eq!(first.0, 201, "{}", first.1);
    assert_eq!(first, again);

    let other = scene.property("rent", &[scene.rui]).await;
    let refused = scene.send(&scene.owner, &other, key, terms()).await;
    assert_eq!(answer_of(&refused), (404, "not_found"));
    let colleague = scene.api.person(scene.owner.workspace_id(), &WHOLE);
    let refused = scene.send(&colleague, &scene.flat, key, terms()).await;
    assert_eq!(answer_of(&refused), (404, "not_found"));
    assert_eq!(scene.rentals().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_property_has_one_rental_in_force_also_at_the_same_instant(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (one, other) = tokio::join!(
        scene.register(&scene.flat, json!({})),
        scene.register(&scene.flat, json!({}))
    );
    let mut statuses = [one.0, other.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    let refused = scene.register(&scene.flat, json!({})).await;
    assert_eq!(answer_of(&refused), (409, "refused"));
    assert_eq!(scene.rentals().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_property_with_a_rental_in_force_stays_rented_and_with_its_landlord(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let flat = scene.property("sale_and_rent", &[scene.rui]).await;
    let saved = scene.register(&flat, json!({})).await;
    assert_eq!(saved.0, 201, "{}", saved.1);

    for status in ["available", "reserved", "off_market"] {
        let refused = scene.set_status(&flat, status).await;
        assert_eq!(answer_of(&refused), (409, "refused"), "{status}");
    }
    let removal = format!("{flat}?version={}", scene.version(&flat).await);
    let refused = scene.call("DELETE", &removal, Value::Null).await;
    assert_eq!(answer_of(&refused), (409, "refused"));

    let kept = scene
        .set_owners(&scene.owner, &flat, &[scene.rui, scene.lia])
        .await;
    assert_eq!(kept.0, 200, "{}", kept.1);
    let assistant = scene.api.person(scene.owner.workspace_id(), &ASSISTANT);
    for (who, message) in [
        (
            &scene.owner,
            "Este proprietário está na locação em vigor deste imóvel. Corrija ou encerre a locação antes.",
        ),
        (&assistant, "Este proprietário não pode sair agora."),
    ] {
        let refused = scene.set_owners(who, &flat, &[scene.lia]).await;
        assert_eq!(answer_of(&refused), (409, "refused"));
        assert_eq!(refused.1["error"]["message"], message);
    }
    let sold = scene.set_status(&flat, "sold").await;
    assert_eq!(sold.0, 200, "{}", sold.1);
}

#[sqlx::test(migrations = false)]
async fn a_sold_property_stays_sold_with_a_rental(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let flat = scene.property("sale_and_rent", &[scene.rui]).await;
    assert_eq!(scene.set_status(&flat, "sold").await.0, 200);
    let saved = scene.register(&flat, json!({})).await;
    assert_eq!(saved.0, 201, "{}", saved.1);
    let property = scene.read(&scene.owner, &flat).await;
    assert_eq!(property["data"]["status"], "sold");
}

#[sqlx::test(migrations = false)]
async fn who_does_not_read_documents_learns_only_until_when_it_is_rented(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let assistant = scene.api.person(scene.owner.workspace_id(), &ASSISTANT);
    let situation = format!("{}/rentals/situation", scene.flat);
    let free = json!({ "is_rented": false, "starts_on": null, "ends_on": null });
    assert_eq!(scene.read(&assistant, &situation).await["data"], free);

    let saved = scene
        .registered(
            json!({ "ends_on": in_days(50), "next_adjustment_on": in_days(5),
            "guarantee": "deposit", "guarantee_ends_on": in_days(6) }),
        )
        .await;
    let rented = json!({ "is_rented": true, "starts_on": in_days(-10), "ends_on": in_days(50) });
    assert_eq!(scene.read(&assistant, &situation).await["data"], rented);

    let kinds = async |who: &Actor| {
        let listed = scene.read(who, "/properties/rental-notices").await;
        let notices = listed["data"].as_array().unwrap().iter();
        let kinds: Vec<_> = notices
            .map(|one| one["notice"]["kind"].as_str().unwrap().to_string())
            .collect();
        (kinds, listed["meta"]["total"].as_u64().unwrap())
    };
    let all = ["adjustment", "guarantee_end", "end"].map(String::from);
    assert_eq!(kinds(&scene.owner).await, (all.to_vec(), 3));
    assert_eq!(kinds(&assistant).await, (vec!["end".to_string()], 1));

    let history = format!("{}/history", scene.flat);
    let history = scene.read(&assistant, &history).await.to_string();
    for out in ["Lia", "250000", saved["id"].as_str().unwrap()] {
        assert!(!history.contains(out), "{out}");
    }

    let one = format!("{}/rentals/{}", scene.flat, saved["id"].as_str().unwrap());
    let of_lia = format!("/properties/rentals-of/{}", scene.lia);
    let version = "?version=1";
    for (method, uri) in [
        ("GET", format!("{}/rentals", scene.flat)),
        ("GET", of_lia),
        ("GET", format!("{one}/changes")),
        (
            "POST",
            format!("{}/rentals?action_id={}", scene.flat, Uuid::now_v7()),
        ),
        ("PUT", one.clone()),
        ("DELETE", format!("{one}{version}")),
        ("POST", format!("{one}/adjustments")),
        (
            "DELETE",
            format!("{one}/adjustments/{}{version}", Uuid::now_v7()),
        ),
        ("PUT", format!("{one}/end")),
        ("POST", format!("{one}/penalty-previews")),
        ("POST", format!("{one}/ending")),
        ("DELETE", format!("{one}/ending{version}")),
        ("POST", format!("{one}/renewal-dismissal{version}")),
    ] {
        let refused = scene.api.json(&assistant, method, &uri, json!({})).await;
        assert_eq!(answer_of(&refused), (403, "forbidden"), "{method} {uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn another_account_finds_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene
        .registered(json!({ "next_adjustment_on": in_days(5) }))
        .await;
    let other = scene.api.person(Uuid::now_v7(), &WHOLE);
    for uri in [
        format!("{}/rentals", scene.flat),
        format!("{}/rentals/situation", scene.flat),
        format!("/properties/rentals-of/{}", scene.lia),
    ] {
        let answer = scene.api.call(&other, "GET", &uri, vec![]).await;
        assert_eq!(answer_of(&answer), (404, "not_found"), "{uri}");
    }
    let notices = scene.read(&other, "/properties/rental-notices").await;
    assert_eq!(
        (&notices["data"], &notices["meta"]["total"]),
        (&json!([]), &json!(0))
    );
}
