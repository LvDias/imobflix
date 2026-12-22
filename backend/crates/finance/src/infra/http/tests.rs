use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::entry_batch::EntryBatch;
use crate::application::ports::{FinanceMember, InMemoryFinanceMembers};
use crate::application::repositories::traits::EntryRepository;
use crate::context::FinanceContext;
use crate::enterprise::entities::Entry;
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::{Catalog, actor, entry_data, member, migrated, owner};

struct Api {
    router: Router,
    members: Arc<InMemoryFinanceMembers>,
    pool: PgPool,
}

impl Api {
    async fn new(pool: PgPool) -> Self {
        migrated(&pool).await;
        let members = Arc::new(InMemoryFinanceMembers::default());
        let context = FinanceContext::new(pool.clone(), members.clone());
        Self {
            router: super::router(context),
            members,
            pool,
        }
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/finance{uri}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let app = self.router.clone().layer(Extension(who.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn get(&self, who: &Actor, uri: &str) -> Value {
        let (status, body) = self.send(who, "GET", uri, Value::Null).await;
        assert_eq!(status, 200, "{uri} {body}");
        body["data"].clone()
    }

    async fn book(&self, who: &Actor, name: &str, kind: &str) -> String {
        let body = json!({ "action_id": Uuid::now_v7(), "name": name, "kind": kind });
        let (status, body) = self.send(who, "POST", "/books", body).await;
        assert_eq!(status, 201, "{body}");
        body["data"]["id"].as_str().unwrap().into()
    }

    fn colleague(&self, workspace_id: Uuid) -> (Actor, FinanceMember) {
        let bia = actor(workspace_id, &["finance:access"]);
        let person = member(bia.user_id());
        self.members.set(workspace_id, vec![person.clone()]);
        (bia, person)
    }
}

fn bodies() -> [(&'static str, Value); 4] {
    [
        (
            "categories",
            json!({ "name": "Cursos", "group": "expense", "risk": null }),
        ),
        (
            "subcategories",
            json!({ "name": "Livros", "category": null }),
        ),
        (
            "accounts",
            json!({ "name": "Reserva", "bank": "Banco Inventado", "last_digits": "0042" }),
        ),
        (
            "cards",
            json!({ "name": "Azul", "limit": 500_000, "closing_day": 31, "due_day": 10, "last_digits": null }),
        ),
    ]
}

#[sqlx::test(migrations = false)]
async fn a_book_is_created_once_opened_to_a_member_and_removed(pool: PgPool) {
    let api = Api::new(pool).await;
    let ana = owner(Uuid::now_v7());
    let (bia, person) = api.colleague(ana.workspace_id());
    let suggested = api.get(&ana, "/starting-categories?kind=business").await;
    assert_eq!(suggested.as_array().unwrap().len(), 21);
    let creation = json!({
        "action_id": Uuid::now_v7(),
        "name": "Empresa",
        "kind": "business",
        "left_out_categories": ["Marketing"],
    });
    let mut ids = Vec::new();
    for _ in 0..2 {
        let (status, created) = api.send(&ana, "POST", "/books", creation.clone()).await;
        assert_eq!(status, 201);
        assert_eq!(created["data"]["member_ids"], json!([]));
        ids.push(created["data"]["id"].clone());
    }
    assert_eq!(ids[0], ids[1]);
    let uri = format!("/books/{}", ids[0].as_str().unwrap());

    let catalog = api.get(&ana, &format!("{uri}/catalog")).await;
    let categories = catalog["categories"].as_array().unwrap();
    assert_eq!(categories.len(), 20);
    let people = categories
        .iter()
        .find(|category| category["name"] == "Pessoas")
        .unwrap();
    assert_eq!(catalog["subcategories"][0]["name"], "Pró-labore");
    assert_eq!(catalog["subcategories"][0]["category"], people["id"]);
    let redemptions: Vec<_> = categories
        .iter()
        .filter(|category| category["group"] == "redemption")
        .map(|category| (category["name"].clone(), category["risk"].clone()))
        .collect();
    assert_eq!(
        redemptions,
        [
            (json!("Resgate de alto risco"), json!("high")),
            (json!("Resgate de baixo risco"), json!("low")),
            (json!("Resgate de médio risco"), json!("medium")),
        ]
    );
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&api.pool)
        .await
        .unwrap();
    assert_eq!(events, 1 + 20 + 1);

    assert_eq!(api.get(&bia, "/books").await, json!([]));
    let members = api.get(&ana, "/members").await;
    assert_eq!(members, json!([{ "id": person.id, "name": person.name }]));
    let body = json!({ "version": 1, "name": "Imobiliária", "member_ids": [person.id] });
    let (status, saved) = api.send(&ana, "PUT", &uri, body.clone()).await;
    assert_eq!((status, &saved["data"]["version"]), (200, &json!(2)));
    let seen = api.get(&bia, "/books").await;
    assert_eq!(seen[0]["name"], "Imobiliária");
    assert_eq!(seen[0]["member_ids"], Value::Null);
    assert_eq!(api.send(&ana, "PUT", &uri, body).await.0, 409);
    let (_, repeated) = api.send(&ana, "POST", "/books", creation).await;
    assert_eq!(repeated["data"], saved["data"]);

    let back = format!("/books?member_id={}", person.id);
    assert_eq!(api.get(&ana, &back).await[0]["id"], ids[0]);
    for (method, uri) in [
        ("GET", back.as_str()),
        ("GET", "/members"),
        ("GET", "/starting-categories?kind=personal"),
        ("DELETE", &uri),
    ] {
        assert_eq!(
            api.send(&bia, method, uri, Value::Null).await.0,
            403,
            "{uri}"
        );
    }

    assert_eq!(api.send(&ana, "DELETE", &uri, Value::Null).await.0, 200);
    assert_eq!(api.get(&ana, "/books").await, json!([]));
    assert_eq!(api.get(&bia, "/books").await, json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_member_with_the_book_manages_its_lists(pool: PgPool) {
    let api = Api::new(pool).await;
    let ana = owner(Uuid::now_v7());
    let (bia, person) = api.colleague(ana.workspace_id());
    let book = api.book(&ana, "Pessoal", "personal").await;
    let access = json!({ "version": 1, "name": "Pessoal", "member_ids": [person.id] });
    let (status, _) = api
        .send(&ana, "PUT", &format!("/books/{book}"), access)
        .await;
    assert_eq!(status, 200);

    for (list, mut body) in bodies() {
        let uri = format!("/books/{book}/{list}");
        let (status, created) = api.send(&bia, "POST", &uri, body.clone()).await;
        assert_eq!(status, 201, "{list} {created}");
        for (field, value) in body.as_object().unwrap() {
            assert_eq!(&created["data"][field], value, "{list} {field}");
        }
        let (status, repeated) = api.send(&bia, "POST", &uri, body.clone()).await;
        assert_eq!((status, &repeated["error"]["field"]), (422, &json!("name")));

        let uri = format!("{uri}/{}", created["data"]["id"].as_str().unwrap());
        body["version"] = json!(1);
        body["name"] = json!("Outro nome");
        let (status, saved) = api.send(&bia, "PUT", &uri, body.clone()).await;
        assert_eq!((status, &saved["data"]["version"]), (200, &json!(2)));
        assert_eq!(api.send(&bia, "PUT", &uri, body).await.0, 409, "{list}");
        let listed = api.get(&bia, &format!("/books/{book}/catalog")).await;
        assert!(listed[list].as_array().unwrap().contains(&saved["data"]));
        assert_eq!(api.send(&bia, "DELETE", &uri, Value::Null).await.0, 200);
        assert_eq!(api.send(&bia, "DELETE", &uri, Value::Null).await.0, 404);
    }
}

#[sqlx::test(migrations = false)]
async fn an_invalid_field_is_named_in_the_answer(pool: PgPool) {
    let api = Api::new(pool).await;
    let ana = owner(Uuid::now_v7());
    let book = api.book(&ana, "Empresa", "business").await;
    let other = api.book(&ana, "Pessoal", "personal").await;
    let foreign =
        api.get(&ana, &format!("/books/{other}/catalog")).await["categories"][0]["id"].clone();
    let [categories, subcategories, accounts, cards] = bodies();
    for ((list, mut body), field, value) in [
        (categories.clone(), "risk", json!("low")),
        (categories.clone(), "group", json!("savings")),
        (categories, "name", json!(" ")),
        (subcategories, "category", foreign),
        (accounts.clone(), "last_digits", json!("4111111111111111")),
        (accounts, "last_digits", json!("123")),
        (cards.clone(), "last_digits", json!("41111")),
        (cards.clone(), "limit", json!(0)),
        (cards.clone(), "limit", json!(10.5)),
        (cards.clone(), "closing_day", json!(32)),
        (cards, "due_day", json!(0)),
    ] {
        body[field] = value;
        let uri = format!("/books/{book}/{list}");
        let (status, refused) = api.send(&ana, "POST", &uri, body).await;
        assert_eq!(status, 422, "{list} {field} {refused}");
        assert_eq!(refused["error"]["field"], field, "{list}");
    }
    let investment = json!({ "name": "Fundo", "group": "redemption" });
    let uri = format!("/books/{book}/categories");
    let (status, refused) = api.send(&ana, "POST", &uri, investment).await;
    assert_eq!((status, &refused["error"]["field"]), (422, &json!("risk")));
}

#[sqlx::test(migrations = false)]
async fn another_workspace_or_a_member_without_the_book_reaches_nothing(pool: PgPool) {
    let api = Api::new(pool).await;
    let ana = owner(Uuid::now_v7());
    let (bia, person) = api.colleague(ana.workspace_id());
    let stranger = owner(Uuid::now_v7());
    let own = api.book(&stranger, "Empresa", "business").await;
    let open = api.book(&ana, "Aberto", "business").await;
    let access = json!({ "version": 1, "name": "Aberto", "member_ids": [person.id] });
    api.send(&ana, "PUT", &format!("/books/{open}"), access)
        .await;
    let closed = api.book(&ana, "Fechado", "business").await;
    let uri = format!("/books/{closed}");

    let mut targets = vec![("GET", format!("{uri}/catalog"), Value::Null)];
    let mut through_own = Vec::new();
    for (list, mut body) in bodies() {
        let (_, created) = api
            .send(&ana, "POST", &format!("{uri}/{list}"), body.clone())
            .await;
        let id = created["data"]["id"].as_str().unwrap();
        targets.push(("POST", format!("{uri}/{list}"), body.clone()));
        body["version"] = json!(1);
        for method in ["PUT", "DELETE"] {
            targets.push((method, format!("{uri}/{list}/{id}"), body.clone()));
            for (who, book) in [(&stranger, &own), (&bia, &open)] {
                let uri = format!("/books/{book}/{list}/{id}");
                through_own.push((who, method, uri, body.clone()));
            }
        }
    }
    let before = api.get(&ana, &format!("{uri}/catalog")).await;
    for (method, uri, body) in &targets {
        for who in [&stranger, &bia] {
            let (status, _) = api.send(who, method, uri, body.clone()).await;
            assert_eq!(status, 404, "{method} {uri}");
        }
    }
    for (who, method, uri, body) in through_own {
        let (status, _) = api.send(who, method, &uri, body).await;
        assert_eq!(status, 404, "{method} {uri}");
    }
    let rename = json!({ "version": 1, "name": "Invadido", "member_ids": [] });
    for (method, body) in [("PUT", rename.clone()), ("DELETE", Value::Null)] {
        assert_eq!(api.send(&stranger, method, &uri, body).await.0, 404);
    }
    let foreign_member = json!({ "version": 1, "name": "Empresa", "member_ids": [person.id] });
    let own = format!("/books/{own}");
    let (status, refused) = api.send(&stranger, "PUT", &own, foreign_member).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("member_ids"))
    );
    let theirs = format!("/books?member_id={}", person.id);
    assert_eq!(api.get(&stranger, &theirs).await, json!([]));
    assert_eq!(api.get(&stranger, "/members").await, json!([]));
    assert_eq!(
        api.get(&stranger, "/books").await.as_array().unwrap().len(),
        1
    );
    assert_eq!(api.get(&ana, &format!("{uri}/catalog")).await, before);
    assert_eq!(
        api.send(&ana, "GET", "/books/1/catalog", Value::Null)
            .await
            .0,
        404
    );
}

#[sqlx::test(migrations = false)]
async fn the_catalog_says_what_entries_use_and_forgets_what_was_removed(pool: PgPool) {
    let api = Api::new(pool).await;
    let ana = owner(Uuid::now_v7());
    let catalog = Catalog::stored(&api.pool, ana.workspace_id()).await;
    let card_entry = catalog.card_entry();
    let category = card_entry.category_id;
    let entries = PostgresEntryRepository::new(api.pool.clone());
    let batch = EntryBatch::new(&ana).create([
        Entry::new(&catalog.book, card_entry).unwrap(),
        Entry::new(&catalog.book, entry_data(category)).unwrap(),
    ]);
    entries.save(&batch).await.unwrap();

    let uri = format!("/books/{}", catalog.book.book_id);
    let listed = api.get(&ana, &format!("{uri}/catalog")).await;
    let used = listed["ids_with_entries"].as_array().unwrap();
    assert_eq!(used.len(), 2);
    assert!(used.contains(&json!(category)) && used.contains(&json!(catalog.card)));

    let (status, body) = api.send(&ana, "DELETE", &uri, Value::Null).await;
    assert_eq!((status, &body["error"]["code"]), (409, &json!("refused")));
    let card = format!("{uri}/cards/{}", catalog.card);
    let (status, body) = api.send(&ana, "DELETE", &card, Value::Null).await;
    assert_eq!((status, &body["error"]["code"]), (409, &json!("refused")));
    let removed = format!("{uri}/categories/{category}");
    assert_eq!(api.send(&ana, "DELETE", &removed, Value::Null).await.0, 200);
    let listed = api.get(&ana, &format!("{uri}/catalog")).await;
    assert_eq!(listed["categories"].as_array().unwrap().len(), 5);
}
