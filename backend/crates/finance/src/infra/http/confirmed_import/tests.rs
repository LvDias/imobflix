use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;
use crate::application::ports::InMemoryFinanceMembers;
use crate::enterprise::value_objects::EntryGroup;
use crate::test_support::{Catalog, actor, insert_transfer, member, migrated, owner};

const OFX: &str = "OFXHEADER:100\n<OFX><STMTTRN><DTPOSTED>20261222<TRNAMT>-15.00<FITID>A1\
<MEMO>Compra inventada</STMTTRN></OFX>";

struct Scene {
    app: Router,
    ana: Actor,
    bia: Actor,
    company: Catalog,
    invited: Uuid,
    id: String,
}

impl Scene {
    async fn send(&self, actor: &Actor, method: &str, uri: &str, body: Body) -> (u16, Value) {
        let book_id = self.company.book.book_id;
        let kind = match uri.contains("?account=") {
            true => "application/octet-stream",
            false => "application/json",
        };
        let request = Request::builder()
            .method(method)
            .uri(format!("/finance/books/{book_id}{uri}"))
            .header("content-type", kind)
            .body(body)
            .unwrap();
        let app = self.app.clone().layer(Extension(actor.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    /// One expense of 15,00 was imported.
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let ana = owner(Uuid::now_v7());
        let bia = actor(ana.workspace_id(), &["finance:access"]);
        let members = Arc::new(InMemoryFinanceMembers::default());
        let invited = member(bia.user_id());
        members.set(ana.workspace_id(), vec![invited.clone()]);
        let context = FinanceContext::new(pool.clone(), members).with_undo_import(true);
        let mut scene = Self {
            app: crate::router(context),
            company: Catalog::stored(pool, ana.workspace_id()).await,
            ana,
            bia,
            invited: invited.id,
            id: String::new(),
        };
        let uri = format!("/statement-imports?account={}", scene.company.account);
        let (status, sent) = scene.send(&scene.ana, "POST", &uri, OFX.into()).await;
        assert_eq!(status, 201, "{sent}");
        let id = sent["data"]["import"]["id"].as_str().unwrap().to_string();
        let category = scene.company.category(EntryGroup::Expense);
        let line = json!({ "number": 1, "situation": "new", "category": category });
        let uri = format!("/statement-imports/{id}/confirmation");
        let body = json!({ "lines": [line] }).to_string();
        let (status, done) = scene.send(&scene.ana, "POST", &uri, body.into()).await;
        assert_eq!(status, 200, "{done}");
        scene.id = id;
        scene
    }

    async fn empty(&self, actor: &Actor, method: &str, uri: &str) -> (u16, Value) {
        self.send(actor, method, uri, Body::empty()).await
    }
}

#[sqlx::test(migrations = false)]
async fn an_import_is_listed_read_and_undone(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (status, list) = scene.empty(&scene.ana, "GET", "/confirmed-imports").await;
    assert_eq!(status, 200, "{list}");
    let listed = &list["data"][0];
    assert_eq!(listed["id"], scene.id);
    assert_eq!(listed["account"]["name"], "Conta");
    assert_eq!(listed["entries"], 1);
    assert_eq!(listed["settled_entries"], 0);
    assert_eq!(listed["undone_at"], Value::Null);
    assert_eq!(list["meta"]["total"], 1);

    let uri = format!("/confirmed-imports/{}", scene.id);
    let (status, read) = scene.empty(&scene.ana, "GET", &uri).await;
    assert_eq!(status, 200, "{read}");
    let item = &read["data"]["items"][0];
    assert_eq!(item["description"], "Compra inventada");
    assert_eq!(item["date"], "2026-12-22");
    assert_eq!(item["amount"], 1_500);
    assert_eq!(item["brings_money_in"], false);
    assert_eq!(item["goes_back_to"], Value::Null);
    assert_eq!(item["blocked_by"], Value::Null);

    let undoing = format!("{uri}/undoing");
    let (status, undone) = scene.empty(&scene.ana, "POST", &undoing).await;
    assert_eq!(status, 200, "{undone}");
    assert!(undone["data"]["undone_at"].is_string());
    let again = scene.empty(&scene.ana, "POST", &undoing).await;
    assert_eq!(again, (200, undone));
    let (_, read) = scene.empty(&scene.ana, "GET", &uri).await;
    assert_eq!(read["data"]["items"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn it_says_what_stops_it_without_the_text_of_a_hidden_transfer(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (workspace_id, book_id) = (scene.ana.workspace_id(), scene.company.book.book_id);
    sqlx::query(
        "INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES ($1, $2, $3)",
    )
    .bind(workspace_id)
    .bind(book_id)
    .bind(scene.invited)
    .execute(&pool)
    .await
    .unwrap();
    let uri = format!("/confirmed-imports/{}", scene.id);
    let (status, _) = scene.empty(&scene.bia, "GET", &uri).await;
    assert_eq!(status, 200, "who opens the book and imported nothing");

    let transfer = insert_transfer(&pool, workspace_id).await;
    let other = Catalog::stored(&pool, workspace_id).await;
    sqlx::query("UPDATE finance.entries SET transfer_id = $1, version = version + 1")
        .bind(transfer)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.entries (id, workspace_id, book_id, entry_date, description, \
         category_id, entry_group, payment_method, amount_cents, status, frequency, origin, \
         transfer_id, version) SELECT $1, workspace_id, $2, entry_date, description, $3, \
         entry_group, payment_method, amount_cents, status, frequency, origin, transfer_id, 1 \
         FROM finance.entries",
    )
    .bind(Uuid::now_v7())
    .bind(other.book.book_id)
    .bind(other.category(EntryGroup::Expense))
    .execute(&pool)
    .await
    .unwrap();
    let (_, read) = scene.empty(&scene.bia, "GET", &uri).await;
    let item = &read["data"]["items"][0];
    assert_eq!(item["blocked_by"], "in_transfer", "{read}");
    assert_eq!(item["description"], "Transferência com outro livro");
    let undoing = format!("{uri}/undoing");
    let (status, refused) = scene.empty(&scene.bia, "POST", &undoing).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
}

#[sqlx::test(migrations = false)]
async fn who_cannot_open_the_book_finds_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let uri = format!("/confirmed-imports/{}", scene.id);
    let undoing = format!("{uri}/undoing");
    let stranger = owner(Uuid::now_v7());
    for actor in [&scene.bia, &stranger] {
        for (method, uri) in [
            ("GET", "/confirmed-imports"),
            ("GET", &uri),
            ("POST", &undoing),
        ] {
            let (status, answer) = scene.empty(actor, method, uri).await;
            assert_eq!(status, 404, "{method} {uri} {answer}");
        }
    }
    let unknown = format!("/confirmed-imports/{}/undoing", Uuid::now_v7());
    assert_eq!(scene.empty(&scene.ana, "POST", &unknown).await.0, 404);
}
