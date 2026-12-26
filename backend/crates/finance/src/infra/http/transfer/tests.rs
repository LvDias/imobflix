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
use crate::enterprise::entities::Book;
use crate::enterprise::value_objects::{BookKind, EntryGroup};
use crate::test_support::{
    Catalog, actor, grant, insert_book, insert_catalog, member, migrated, owner,
};

struct Scene {
    app: Router,
    ana: Actor,
    bia: Actor,
    company: Catalog,
    personal: Catalog,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let ana = owner(Uuid::now_v7());
        let workspace_id = ana.workspace_id();
        let bia = actor(workspace_id, &["finance:access"]);
        let person = member(bia.user_id());
        let company = catalog(pool, workspace_id, "Empresa", BookKind::Business).await;
        grant(pool, &company.1, person.id).await;
        let personal = catalog(pool, workspace_id, "Pessoal", BookKind::Personal).await;
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, vec![person]);
        Self {
            app: crate::router(FinanceContext::new(pool.clone(), members)),
            ana,
            bia,
            company: company.0,
            personal: personal.0,
        }
    }

    fn transfer(&self) -> Value {
        json!({
            "action_id": Uuid::now_v7(),
            "date": "2026-01-28",
            "amount": 350_000,
            "status": "settled",
            "description": "Retirada para Pessoal",
            "sender": {
                "book": self.company.book.book_id,
                "category": self.company.category(EntryGroup::Withdrawal),
                "account": self.company.account,
            },
            "receiver": {
                "book": self.personal.book.book_id,
                "category": self.personal.category(EntryGroup::Income),
                "subcategory": self.personal.subcategory,
            },
        })
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/finance{uri}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let app = self.app.clone().layer(Extension(who.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn created(&self, uri: &str, body: Value) -> Value {
        let (status, body) = self.send(&self.ana, "POST", uri, body).await;
        assert_eq!(status, 201, "{body}");
        body["data"].clone()
    }

    fn reconciliation(&self, paired: bool) -> String {
        format!(
            "/reconciliation?company_book={}&personal_book={}&year=2026&paired={paired}",
            self.company.book.book_id, self.personal.book.book_id
        )
    }
}

async fn catalog(pool: &PgPool, workspace_id: Uuid, name: &str, kind: BookKind) -> (Catalog, Book) {
    let book = insert_book(pool, workspace_id, name, kind).await;
    let catalog = Catalog::for_book(workspace_id, book.id());
    insert_catalog(pool, &catalog.book).await.unwrap();
    (catalog, book)
}

fn uri(transfer: &Value) -> String {
    format!("/transfers/{}", transfer["id"].as_str().unwrap())
}

fn changed_side(side: &Value) -> Value {
    json!({
        "description": "Retirada de janeiro",
        "category": side["entry"]["category"]["id"],
        "subcategory": null,
        "account": null,
        "note": null,
    })
}

#[sqlx::test(migrations = false)]
async fn a_transfer_is_registered_read_changed_and_removed_as_one(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let body = scene.transfer();
    let transfer = scene.created("/transfers", body.clone()).await;
    assert_eq!(scene.created("/transfers", body).await, transfer);
    let version = transfer["version"].as_str().unwrap();
    assert_eq!(transfer["expense"], Value::Null);
    assert_eq!(transfer["sender"]["book"]["name"], "Empresa");
    assert_eq!(transfer["receiver"]["book"]["name"], "Pessoal");
    let sent = &transfer["sender"]["entry"];
    assert_eq!(sent["group"], "withdrawal");
    assert_eq!(sent["account"]["name"], "Conta");
    assert_eq!(sent["origin"], "transfer");
    assert_eq!(sent["transfer_id"], transfer["id"]);

    let uri = uri(&transfer);
    let read = scene.send(&scene.ana, "GET", &uri, Value::Null).await;
    assert_eq!(read, (200, json!({ "data": transfer })));

    let mut change = json!({
        "version": version,
        "date": "2026-02-01",
        "amount": 400_000,
        "status": "pending",
        "sender": changed_side(&transfer["sender"]),
        "receiver": changed_side(&transfer["receiver"]),
        "expense": null,
    });
    let (status, _) = scene.send(&scene.bia, "PUT", &uri, change.clone()).await;
    assert_eq!(status, 403);
    let (status, saved) = scene.send(&scene.ana, "PUT", &uri, change.clone()).await;
    assert_eq!(status, 200, "{saved}");
    for side in ["sender", "receiver"] {
        let entry = &saved["data"][side]["entry"];
        assert_eq!(entry["date"], "2026-02-01");
        assert_eq!(entry["amount"], 400_000);
        assert_eq!(entry["status"], "pending");
        assert_eq!(entry["description"], "Retirada de janeiro");
    }
    let (status, stale) = scene.send(&scene.ana, "PUT", &uri, change.clone()).await;
    assert_eq!((status, &stale["error"]["code"]), (409, &json!("conflict")));
    change.as_object_mut().unwrap().remove("expense");
    let (status, _) = scene.send(&scene.ana, "PUT", &uri, change).await;
    assert_eq!(status, 422);

    let stale = format!("?version={version}");
    let current = format!("?version={}", saved["data"]["version"].as_str().unwrap());
    for (who, query, expected) in [
        (&scene.ana, "", 422),
        (&scene.ana, stale.as_str(), 409),
        (&scene.bia, current.as_str(), 403),
        (&scene.ana, current.as_str(), 200),
        (&scene.ana, current.as_str(), 404),
    ] {
        let uri = format!("{uri}{query}");
        let (status, _) = scene.send(who, "DELETE", &uri, Value::Null).await;
        assert_eq!(status, expected, "{query}");
    }
    let audited: Vec<(String, i64)> = sqlx::query_as(
        "SELECT payload ->> 'action', count(*) FROM kernel.outbox \
         WHERE payload ->> 'entity' = 'finance.entry' GROUP BY 1 ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let expected = ["created", "deleted", "updated"].map(|action| (action.into(), 2));
    assert_eq!(audited, expected);
}

#[sqlx::test(migrations = false)]
async fn who_opens_one_book_sees_that_side_without_the_other(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let transfer = scene.created("/transfers", scene.transfer()).await;
    let entry = &transfer["sender"]["entry"];
    let list = format!("/books/{}/entries", scene.company.book.book_id);
    let (status, listed) = scene.send(&scene.bia, "GET", &list, Value::Null).await;
    assert_eq!(status, 200);
    let seen = &listed["data"][0];
    assert_eq!(seen["id"], entry["id"]);
    assert_eq!(seen["has_hidden_side"], true);
    assert_eq!(seen["description"], "Transferência com outro livro");
    assert_eq!(seen["transfer_id"], Value::Null);
    assert!(!listed.to_string().contains("Pessoal"));

    let found = format!("{list}?text=retirada");
    let (_, listed) = scene.send(&scene.bia, "GET", &found, Value::Null).await;
    assert_eq!(listed["data"], json!([]));

    let entry = format!("{list}/{}?version=1", entry["id"].as_str().unwrap());
    for (method, uri) in [
        ("GET", uri(&transfer)),
        ("DELETE", format!("{}?version=2", uri(&transfer))),
        ("DELETE", format!("{}/pair?version=2", uri(&transfer))),
        ("DELETE", entry),
    ] {
        let (status, body) = scene.send(&scene.bia, method, &uri, Value::Null).await;
        assert_eq!(status, 403, "{method} {uri}");
        assert!(!body.to_string().contains("Pessoal"));
    }
    let (status, _) = scene
        .send(&scene.bia, "GET", &scene.reconciliation(false), Value::Null)
        .await;
    assert_eq!(status, 404);
}

#[sqlx::test(migrations = false)]
async fn personal_money_waits_in_the_reconciliation_until_it_is_paired_and_undone(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let company = &scene.company;
    let body = json!({
        "action_id": Uuid::now_v7(),
        "book": company.book.book_id,
        "date": "2026-01-11",
        "amount": 18_745,
        "status": "settled",
        "description": "Combustível de visitas",
        "note": "Três visitas",
        "expense": { "category": company.category(EntryGroup::Expense) },
        "receiver": { "category": company.category(EntryGroup::Contribution) },
    });
    let paid = scene.created("/personal-money-expenses", body).await;
    assert_eq!(paid["sender"], Value::Null);
    assert_eq!(paid["expense"]["entry"]["note"], "Três visitas");

    let bought = json!({
        "action_id": Uuid::now_v7(),
        "date": "2026-01-13",
        "description": "Combustível",
        "category": scene.personal.category(EntryGroup::Expense),
        "payment_method": "pix",
        "amount": 18_745,
        "status": "settled",
        "frequency": "once",
    });
    let personal = scene.personal.book.book_id;
    scene
        .created(&format!("/books/{personal}/entries"), bought)
        .await;

    let read = async |paired: bool| {
        let uri = scene.reconciliation(paired);
        let (status, body) = scene.send(&scene.ana, "GET", &uri, Value::Null).await;
        assert_eq!(status, 200, "{body}");
        body
    };
    let waiting = read(false).await;
    let zero = json!({ "total": 0, "paired": 0, "unpaired": 0 });
    assert_eq!(
        waiting["totals"],
        json!({
            "withdrawal": zero,
            "contribution": { "total": 18_745, "paired": 0, "unpaired": 18_745 },
            "paired_count": 0,
            "unpaired_count": 1,
        })
    );
    let item = &waiting["data"][0];
    let suggestion = &item["suggestions"][0];
    assert_eq!(suggestion["description"], "Combustível");
    let pair = json!({
        "entry": {
            "book": company.book.book_id,
            "id": item["entry"]["id"],
            "version": item["entry"]["version"],
        },
        "counterpart": {
            "book": personal,
            "id": suggestion["id"],
            "version": suggestion["version"],
        },
    });
    let paired = scene.created("/pairs", pair.clone()).await;
    assert_eq!(paired["id"], paid["id"]);
    assert_eq!(paired["sender"]["entry"]["date"], "2026-01-13");
    assert_eq!(paired["receiver"]["entry"]["date"], "2026-01-11");
    let (status, refused) = scene.send(&scene.ana, "POST", "/pairs", pair).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );

    assert_eq!(read(false).await["data"], json!([]));
    let other = read(true).await["data"][0]["counterpart"].clone();
    assert_eq!(other["transfer_id"], paired["id"]);
    assert_eq!(other["transfer_version"], paired["version"]);
    assert_eq!(other["book"]["name"], "Pessoal");
    let version = paired["version"].as_str().unwrap();
    let undo = format!("{}/pair?version={version}", uri(&paired));
    let (status, _) = scene.send(&scene.ana, "DELETE", &undo, Value::Null).await;
    assert_eq!(status, 200);

    let missing = json!({
        "action_id": Uuid::now_v7(),
        "entry": {
            "book": company.book.book_id,
            "id": item["entry"]["id"],
            "version": item["entry"]["version"],
        },
        "side": { "book": personal, "category": scene.personal.category(EntryGroup::Expense) },
        "description": "Combustível da empresa",
    });
    let completed = scene.created("/missing-sides", missing).await;
    assert_eq!(completed["id"], paid["id"]);
    assert_eq!(completed["sender"]["entry"]["date"], "2026-01-11");
    assert_eq!(completed["sender"]["entry"]["amount"], 18_745);
    let books: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.entries")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(books, 4);
}

impl Scene {
    /// Both already looked for the key, and found nothing.
    async fn twice_at_once(&self, pool: &PgPool, uri: &str, body: Value) -> Value {
        let mut held = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE finance.actions IN SHARE MODE")
            .execute(&mut *held)
            .await
            .unwrap();
        let release = async {
            wait_for_two(pool, uri).await;
            held.commit().await.unwrap();
        };
        let (one, other, ()) = tokio::join!(
            self.send(&self.ana, "POST", uri, body.clone()),
            self.send(&self.ana, "POST", uri, body),
            release
        );
        assert_eq!((one.0, other.0), (201, 201), "{uri} {} {}", one.1, other.1);
        assert_eq!(one.1["data"]["id"], other.1["data"]["id"], "{uri}");
        one.1["data"].clone()
    }
}

async fn wait_for_two(pool: &PgPool, uri: &str) {
    for _ in 0..1_000 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting >= 2 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("{uri}: fewer than 2 waited for a lock");
}

#[sqlx::test(migrations = false)]
async fn whatever_is_sent_twice_at_the_same_instant_is_saved_once(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let company = &scene.company;
    let personal = scene.personal.book.book_id;
    let personal_money = json!({
        "book": company.book.book_id, "date": "2026-01-11", "amount": 18_745,
        "status": "settled", "description": "Combustível de visitas",
        "expense": { "category": company.category(EntryGroup::Expense) },
        "receiver": { "category": company.category(EntryGroup::Contribution) },
    });
    let debt = json!({
        "name": "Cartão antigo", "balance": 320_000, "monthly_rate": "12.50",
        "monthly_payment": 60_000, "card": null,
    });
    let loan = json!({
        "name": "Carro", "installment": 125_000, "total_installments": 48,
        "paid_installments": 30, "next_due_on": "2026-01-31", "monthly_rate": "1.5",
    });
    let asset = json!({
        "name": "Sala", "kind": "property", "value": 42_000_000,
        "valued_on": "2026-01-10", "note": null,
    });
    let book = json!({ "name": "Loja", "kind": "business", "left_out_categories": [] });
    let mut contribution = Value::Null;
    for (uri, mut body) in [
        ("/transfers".to_owned(), scene.transfer()),
        ("/personal-money-expenses".to_owned(), personal_money),
        (format!("/books/{personal}/card-debts"), debt),
        (format!("/books/{personal}/loans"), loan),
        (format!("/books/{personal}/assets"), asset),
        ("/books".to_owned(), book),
    ] {
        body["action_id"] = json!(Uuid::now_v7());
        let saved = scene.twice_at_once(&pool, &uri, body).await;
        if uri == "/personal-money-expenses" {
            contribution = saved["receiver"]["entry"].clone();
        }
    }
    let missing = json!({
        "action_id": Uuid::now_v7(),
        "entry": {
            "book": company.book.book_id,
            "id": contribution["id"],
            "version": contribution["version"],
        },
        "side": { "book": personal, "category": scene.personal.category(EntryGroup::Expense) },
        "description": "Combustível da empresa",
    });
    scene.twice_at_once(&pool, "/missing-sides", missing).await;

    // Two of the transfer, two of the personal money and the side that was missing.
    let saved: Vec<i64> = sqlx::query_scalar(
        "SELECT count(*) FROM finance.entries UNION ALL SELECT count(*) FROM finance.transfers \
         UNION ALL SELECT count(*) FROM finance.card_debts \
         UNION ALL SELECT count(*) FROM finance.loans \
         UNION ALL SELECT count(*) FROM finance.assets \
         UNION ALL SELECT count(*) FROM finance.books",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(saved, [5, 2, 1, 1, 1, 3]);
}
