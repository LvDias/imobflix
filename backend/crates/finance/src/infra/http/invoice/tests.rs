use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, clock};
use sqlx::PgPool;
use time::{Date, Duration};
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::EntryRepository;
use crate::context::FinanceContext;
use crate::enterprise::entities::{Entry, EntryData};
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::{Catalog, actor, member, migrated, owner};

struct Scene {
    app: Router,
    pool: PgPool,
    ana: Actor,
    bia: Actor,
    catalog: Catalog,
    today: Date,
}

impl Scene {
    async fn new(pool: PgPool) -> Self {
        migrated(&pool).await;
        let ana = owner(Uuid::now_v7());
        let bia = actor(ana.workspace_id(), &["finance:access"]);
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(ana.workspace_id(), vec![member(bia.user_id())]);
        Self {
            app: crate::router(FinanceContext::new(pool.clone(), members)),
            catalog: Catalog::stored(&pool, ana.workspace_id()).await,
            pool,
            ana,
            bia,
            today: clock::business_date(clock::now()),
        }
    }

    fn book(&self) -> String {
        format!("/finance/books/{}", self.catalog.book.book_id)
    }

    fn card(&self) -> String {
        format!("{}/cards/{}", self.book(), self.catalog.card)
    }

    async fn buy(&self, date: Date) -> Entry {
        let data = EntryData {
            date,
            ..self.catalog.card_entry()
        };
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.ana).create([entry.clone()]);
        PostgresEntryRepository::new(self.pool.clone())
            .save(&batch)
            .await
            .unwrap();
        entry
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

    async fn get(&self, uri: &str) -> Value {
        let (status, body) = self.send(&self.ana, "GET", uri, Value::Null).await;
        assert_eq!(status, 200, "{uri} {body}");
        body["data"].clone()
    }

    fn payment(&self) -> Value {
        json!({
            "action_id": Uuid::now_v7(),
            "total": 10_000,
            "account": self.catalog.account,
            "date": self.today.to_string(),
        })
    }
}

#[sqlx::test(migrations = false)]
async fn a_late_invoice_is_seen_moved_paid_and_undone(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let bought = scene.buy(scene.today - Duration::days(100)).await;
    let cards = scene.get(&format!("{}/cards", scene.book())).await;
    let usage = &cards[0];
    assert_eq!(
        (&usage["limit"], &usage["used"], &usage["available"]),
        (&json!(1_000_000), &json!(10_000), &json!(990_000))
    );
    assert_eq!(usage["invoice"]["status"], "late");
    let closing = usage["invoice"]["closing_on"].as_str().unwrap();
    let uri = format!("{}/invoices/{closing}", scene.card());
    let invoice = scene.get(&uri).await;
    assert_eq!(invoice["summary"], usage["invoice"]);
    assert_eq!(invoice["card"]["name"], "Cartão");
    assert_eq!(invoice["entries"][0]["id"], json!(bought.id()));
    assert_eq!(invoice["payments"], json!([]));

    let place = format!("{}/entries/{}/invoice", scene.book(), bought.id());
    let found = scene.get(&place).await;
    assert_eq!(found["current"]["closing_on"], closing);
    assert_eq!(found["next"], invoice["next"]);
    let next = json!({ "closing_on": invoice["next"]["closing_on"] });
    let (status, moved) = scene.send(&scene.ana, "PUT", &place, next.clone()).await;
    assert_eq!((status, &moved["data"]["next"]), (200, &Value::Null));
    assert_eq!(moved["data"]["current"], invoice["next"]);
    assert_eq!(scene.get(&uri).await["summary"]["status"], Value::Null);
    let back = json!({ "closing_on": closing });
    assert_eq!(scene.send(&scene.ana, "PUT", &place, back).await.0, 200);

    let pay = format!("{uri}/payments");
    let mut wrong = scene.payment();
    wrong["total"] = json!(1);
    let (status, refused) = scene.send(&scene.ana, "POST", &pay, wrong).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("R$ 100,00"), "{message}");
    let body = scene.payment();
    let (status, paid) = scene.send(&scene.ana, "POST", &pay, body.clone()).await;
    assert_eq!(status, 201, "{paid}");
    assert_eq!(paid["data"]["account"]["name"], "Conta");
    assert_eq!(paid["data"]["entry_count"], 1);
    let again = scene.send(&scene.ana, "POST", &pay, body).await;
    assert_eq!(again, (201, paid.clone()));
    let invoice = scene.get(&uri).await;
    assert_eq!(invoice["summary"]["status"], "paid");
    assert_eq!(invoice["payments"], json!([paid["data"]]));
    assert_eq!(invoice["entries"][0]["status"], "settled");
    assert_eq!(scene.send(&scene.ana, "PUT", &place, next).await.0, 409);

    let id = paid["data"]["id"].as_str().unwrap();
    let undo = format!("{}/invoice-payments/{id}", scene.card());
    let (status, undone) = scene.send(&scene.ana, "DELETE", &undo, Value::Null).await;
    assert_eq!((status, &undone), (200, &paid));
    assert_eq!(scene.get(&uri).await["summary"], usage["invoice"]);
    let (status, _) = scene.send(&scene.ana, "DELETE", &undo, Value::Null).await;
    assert_eq!(status, 404);
}

#[sqlx::test(migrations = false)]
async fn a_wrong_field_is_named_and_a_wrong_address_is_not_found(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let bought = scene.buy(scene.today - Duration::days(100)).await;
    let cards = scene.get(&format!("{}/cards", scene.book())).await;
    let closing = cards[0]["invoice"]["closing_on"].as_str().unwrap();
    let pay = format!("{}/invoices/{closing}/payments", scene.card());
    for (field, value) in [
        ("account", json!(scene.catalog.card)),
        ("date", json!((scene.today + Duration::days(1)).to_string())),
        ("date", json!("31/12/2025")),
        ("total", json!(10.5)),
        ("action_id", json!("1")),
    ] {
        let mut body = scene.payment();
        body[field] = value;
        let (status, refused) = scene.send(&scene.ana, "POST", &pay, body).await;
        assert_eq!(
            (status, &refused["error"]["field"]),
            (422, &json!(field)),
            "{refused}"
        );
    }
    let place = format!("{}/entries/{}/invoice", scene.book(), bought.id());
    let far = json!({ "closing_on": "2020-01-25" });
    let (status, refused) = scene.send(&scene.ana, "PUT", &place, far).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("closing_on"))
    );
    for wrong in ["2026-01-24", "2026-13-01", "janeiro", "-9999-01-25"] {
        let uri = format!("{}/invoices/{wrong}", scene.card());
        let (status, _) = scene.send(&scene.ana, "GET", &uri, Value::Null).await;
        assert_eq!(status, 404, "{wrong}");
    }
}

#[sqlx::test(migrations = false)]
async fn another_workspace_or_a_member_without_the_book_reaches_no_invoice(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let bought = scene.buy(scene.today - Duration::days(100)).await;
    let cards = scene.get(&format!("{}/cards", scene.book())).await;
    let closing = cards[0]["invoice"]["closing_on"].as_str().unwrap();
    let stranger = owner(Uuid::now_v7());
    let own = Catalog::stored(&scene.pool, stranger.workspace_id()).await;
    let invoice = |book: &str, card: Uuid| format!("{book}/cards/{card}/invoices/{closing}");
    let own_book = format!("/finance/books/{}", own.book.book_id);
    let to = json!({ "closing_on": closing });
    let mut paid = Vec::new();
    let pay = format!("{}/payments", invoice(&scene.book(), scene.catalog.card));
    for (method, book, who) in [
        ("GET", scene.book(), &stranger),
        ("GET", scene.book(), &scene.bia),
        ("GET", own_book, &stranger),
    ] {
        let card = scene.catalog.card;
        let uri = invoice(&book, card);
        let undo = format!("{book}/cards/{card}/invoice-payments/{}", Uuid::now_v7());
        let place = format!("{book}/entries/{}/invoice", bought.id());
        for (method, uri, body) in [
            (method, uri.clone(), Value::Null),
            ("POST", format!("{uri}/payments"), scene.payment()),
            ("DELETE", undo, Value::Null),
            ("GET", place.clone(), Value::Null),
            ("PUT", place, to.clone()),
        ] {
            let (status, _) = scene.send(who, method, &uri, body).await;
            assert_eq!(status, 404, "{method} {uri}");
        }
        paid.push(book);
    }
    for who in [&stranger, &scene.bia] {
        let uri = format!("{}/cards", scene.book());
        assert_eq!(scene.send(who, "GET", &uri, Value::Null).await.0, 404);
    }
    let (status, payment) = scene.send(&scene.ana, "POST", &pay, scene.payment()).await;
    assert_eq!(status, 201);
    let id = payment["data"]["id"].as_str().unwrap();
    for (book, who) in paid.iter().zip([&stranger, &scene.bia, &stranger]) {
        let undo = format!("{book}/cards/{}/invoice-payments/{id}", scene.catalog.card);
        let (status, _) = scene.send(who, "DELETE", &undo, Value::Null).await;
        assert_eq!(status, 404, "{undo}");
    }
}
