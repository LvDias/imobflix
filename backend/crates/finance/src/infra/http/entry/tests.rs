use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::InMemoryFinanceMembers;
use crate::context::FinanceContext;
use crate::enterprise::value_objects::EntryGroup;
use crate::test_support::{Catalog, migrated, owner};

struct Scene {
    app: Router,
    ana: Actor,
    catalog: Catalog,
    entries: String,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let ana = owner(Uuid::now_v7());
        let catalog = Catalog::stored(pool, ana.workspace_id()).await;
        let members = Arc::new(InMemoryFinanceMembers::default());
        Self {
            app: crate::router(FinanceContext::new(pool.clone(), members)),
            ana,
            entries: format!("/finance/books/{}/entries", catalog.book.book_id),
            catalog,
        }
    }

    fn body(&self) -> Value {
        json!({
            "action_id": Uuid::now_v7(),
            "date": "2026-01-31",
            "description": "Venda",
            "category": self.catalog.category(EntryGroup::Income),
            "subcategory": self.catalog.subcategory,
            "payment_method": "pix",
            "account": self.catalog.account,
            "card": null,
            "amount": 100_000,
            "status": "pending",
            "frequency": "once",
            "note": null,
        })
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let app = self.app.clone().layer(Extension(who.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }
}

fn with(mut body: Value, changes: Value) -> Value {
    let fields = body.as_object_mut().unwrap();
    fields.extend(changes.as_object().unwrap().clone());
    body
}

#[sqlx::test(migrations = false)]
async fn an_entry_is_registered_listed_changed_settled_and_removed(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ignored = json!({
        "group": "expense",
        "origin": "transfer",
        "transfer_id": Uuid::now_v7(),
        "invoice_payment_id": Uuid::now_v7(),
        "external_reference": "linha 1",
    });
    let body = with(scene.body(), ignored);
    let (status, created) = scene
        .send(&scene.ana, "POST", &scene.entries, body.clone())
        .await;
    assert_eq!(status, 201, "{created}");
    let entry = created["data"][0].clone();
    assert_eq!(
        entry,
        json!({
            "id": entry["id"],
            "version": 1,
            "date": "2026-01-31",
            "description": "Venda",
            "group": "income",
            "category": { "id": body["category"], "name": "Categoria income" },
            "subcategory": { "id": body["subcategory"], "name": "Subcategoria" },
            "payment_method": "pix",
            "account": { "id": body["account"], "name": "Conta" },
            "card": null,
            "amount": 100_000,
            "status": "pending",
            "frequency": "once",
            "note": null,
            "external_reference": "linha 1",
            "installment": null,
            "origin": "manual",
            "origin_id": null,
            "transfer_id": null,
            "invoice_payment_id": null,
            "is_linked": false,
            "has_hidden_side": false,
        })
    );
    let repeated = scene.send(&scene.ana, "POST", &scene.entries, body).await;
    assert_eq!(repeated, (201, created));

    let uri = format!("{}/{}", scene.entries, entry["id"].as_str().unwrap());
    let change = with(scene.body(), json!({ "version": 1, "amount": 5_000 }));
    let (status, changed) = scene.send(&scene.ana, "PUT", &uri, change.clone()).await;
    assert_eq!(status, 200, "{changed}");
    assert_eq!(changed["data"]["amount"], 5_000);
    assert_eq!(changed["data"]["external_reference"], "linha 1");
    let (status, stale) = scene.send(&scene.ana, "PUT", &uri, change).await;
    assert_eq!((status, &stale["error"]["code"]), (409, &json!("conflict")));

    let settlement = json!({ "version": 2, "date": "2026-02-02" });
    let settle = format!("{uri}/settlement");
    let (status, settled) = scene.send(&scene.ana, "POST", &settle, settlement).await;
    assert_eq!(status, 200, "{settled}");
    assert_eq!(settled["data"]["status"], "settled");
    assert_eq!(settled["data"]["date"], "2026-02-02");
    let found = scene.send(&scene.ana, "GET", &uri, json!({})).await;
    assert_eq!(found, (200, settled.clone()));

    let query = "year=2026&month=2&group=income,redemption&status=counted&text=venda";
    let list = format!("{}?{query}", scene.entries);
    let (status, listed) = scene.send(&scene.ana, "GET", &list, json!({})).await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(
        listed,
        json!({
            "data": [settled["data"]],
            "meta": { "page": 1, "per_page": 20, "total": 1 },
            "totals": {
                "income": 5_000,
                "expense": 0,
                "investment": 0,
                "redemption": 0,
                "contribution": 0,
                "withdrawal": 0,
            },
        })
    );

    for (query, expected) in [("", 422), ("?version=2", 409)] {
        let remove = format!("{uri}{query}");
        let refused = scene.send(&scene.ana, "DELETE", &remove, json!({})).await;
        assert_eq!(refused.0, expected, "{query}");
    }
    let remove = format!("{uri}?version=3");
    let (status, removed) = scene.send(&scene.ana, "DELETE", &remove, json!({})).await;
    assert_eq!((status, &removed["data"][0]), (200, &settled["data"]));
    let gone = scene.send(&scene.ana, "GET", &uri, json!({})).await;
    assert_eq!(gone.0, 404);
}

#[sqlx::test(migrations = false)]
async fn a_split_and_the_removal_of_the_next_ones_go_through_the_routes(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let body = with(scene.body(), json!({ "installments": 3 }));
    let (status, created) = scene.send(&scene.ana, "POST", &scene.entries, body).await;
    assert_eq!(status, 201, "{created}");
    let parts = created["data"].as_array().unwrap();
    let summary: Vec<_> = parts
        .iter()
        .map(|part| (&part["date"], &part["amount"], &part["installment"]))
        .collect();
    let part = |number| json!({ "number": number, "count": 3 });
    assert_eq!(
        summary,
        [
            (&json!("2026-01-31"), &json!(33_334), &part(1)),
            (&json!("2026-02-28"), &json!(33_333), &part(2)),
            (&json!("2026-03-31"), &json!(33_333), &part(3)),
        ]
    );
    let second = parts[1]["id"].as_str().unwrap();
    let uri = format!("{}/{second}?version=1&scope=following", scene.entries);
    let (status, removed) = scene.send(&scene.ana, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 200, "{removed}");
    assert_eq!(removed["data"].as_array().unwrap(), &parts[1..]);
}

#[sqlx::test(migrations = false)]
async fn an_invalid_field_is_refused_on_its_name_and_saves_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let foreign = Uuid::now_v7();
    for (changes, field) in [
        (json!({ "amount": 10.5 }), "amount"),
        (json!({ "amount": 10.0 }), "amount"),
        (json!({ "amount": "10" }), "amount"),
        (json!({ "amount": 0 }), "amount"),
        (json!({ "amount": -1 }), "amount"),
        (json!({ "amount": 100_000_000_000_i64 }), "amount"),
        (json!({ "amount": u64::MAX }), "amount"),
        (json!({ "date": "2026-02-30" }), "date"),
        (json!({ "description": " " }), "description"),
        (json!({ "category": foreign }), "category"),
        (json!({ "subcategory": foreign }), "subcategory"),
        (json!({ "account": foreign }), "account"),
        (json!({ "card": foreign }), "card"),
        (json!({ "payment_method": "cheque" }), "payment_method"),
        (json!({ "status": "counted" }), "status"),
        (json!({ "installments": 1 }), "installments"),
        (json!({ "installments": 121 }), "installments"),
        (json!({ "installments": 2.5 }), "installments"),
    ] {
        let body = with(scene.body(), changes.clone());
        let (status, refused) = scene.send(&scene.ana, "POST", &scene.entries, body).await;
        assert_eq!(status, 422, "{changes}");
        assert_eq!(refused["error"]["field"], field, "{changes}");
    }
    for (query, field) in [
        ("group=income,segredo", "group"),
        ("status=open", "status"),
        ("month=1", "year"),
        ("year=2026&month=13", "month"),
        ("per_page=101", "per_page"),
    ] {
        let uri = format!("{}?{query}", scene.entries);
        let (status, refused) = scene.send(&scene.ana, "GET", &uri, json!({})).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    let (_, listed) = scene
        .send(&scene.ana, "GET", &scene.entries, json!({}))
        .await;
    assert_eq!(listed["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_change_with_a_field_left_out_or_a_fraction_of_a_cent_is_refused(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, created) = scene
        .send(&scene.ana, "POST", &scene.entries, scene.body())
        .await;
    let id = created["data"][0]["id"].as_str().unwrap();
    let uri = format!("{}/{id}", scene.entries);
    for field in ["subcategory", "account", "card", "note", "version"] {
        let mut body = with(scene.body(), json!({ "version": 1 }));
        body.as_object_mut().unwrap().remove(field);
        let (status, _) = scene.send(&scene.ana, "PUT", &uri, body).await;
        assert_eq!(status, 422, "{field}");
    }
    let body = with(scene.body(), json!({ "version": 1, "amount": 10.5 }));
    let (status, refused) = scene.send(&scene.ana, "PUT", &uri, body).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("amount"))
    );
}

#[sqlx::test(migrations = false)]
async fn another_workspace_never_reaches_an_entry(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, created) = scene
        .send(&scene.ana, "POST", &scene.entries, scene.body())
        .await;
    let id = created["data"][0]["id"].as_str().unwrap();
    let uri = format!("{}/{id}", scene.entries);
    let change = with(scene.body(), json!({ "version": 1 }));
    let settlement = json!({ "version": 1, "date": "2026-02-02" });
    let bia = owner(Uuid::now_v7());
    for (method, uri, body) in [
        ("GET", scene.entries.clone(), json!({})),
        ("POST", scene.entries.clone(), scene.body()),
        ("GET", uri.clone(), json!({})),
        ("PUT", uri.clone(), change),
        ("DELETE", format!("{uri}?version=1"), json!({})),
        ("POST", format!("{uri}/settlement"), settlement),
        ("GET", "/finance/books/abc/entries".into(), json!({})),
        ("GET", format!("{}/abc", scene.entries), json!({})),
    ] {
        let (status, body) = scene.send(&bia, method, &uri, body).await;
        assert_eq!(status, 404, "{method} {uri} {body}");
    }
    let kept = scene.send(&scene.ana, "GET", &uri, json!({})).await.1;
    assert_eq!(kept["data"], created["data"][0]);
}

#[sqlx::test(migrations = false)]
async fn a_repetition_finds_the_entry_even_after_its_category_was_removed(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let body = scene.body();
    let first = scene
        .send(&scene.ana, "POST", &scene.entries, body.clone())
        .await;
    assert_eq!(first.0, 201);
    sqlx::query("UPDATE finance.categories SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let again = scene.send(&scene.ana, "POST", &scene.entries, body).await;
    assert_eq!(again, first);
    let (status, _) = scene
        .send(&scene.ana, "POST", &scene.entries, scene.body())
        .await;
    assert_eq!(status, 422);
}

#[sqlx::test(migrations = false)]
async fn the_same_action_id_from_two_people_makes_two_entries(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let caio = owner(scene.ana.workspace_id());
    let body = scene.body();
    let first = scene
        .send(&scene.ana, "POST", &scene.entries, body.clone())
        .await;
    let second = scene.send(&caio, "POST", &scene.entries, body).await;
    assert_eq!((first.0, second.0), (201, 201));
    assert_ne!(first.1["data"][0]["id"], second.1["data"][0]["id"]);
}
