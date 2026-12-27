use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, DEAL_CLOSED, DEAL_REOPENED, OutboxEvent, UseCaseError};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::InMemoryFinanceMembers;
use crate::context::FinanceContext;
use crate::enterprise::value_objects::{BookKind, EntryGroup};
use crate::infra::events::DealConsumer;
use crate::test_support::{
    Catalog, actor, grant, insert_book, insert_catalog, member, migrated, owner,
};

struct Scene {
    app: Router,
    consumer: DealConsumer,
    pool: PgPool,
    ana: Actor,
    bia: Actor,
    caio: Actor,
    company: Catalog,
    personal: Catalog,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let ana = owner(Uuid::now_v7());
        let workspace_id = ana.workspace_id();
        let [bia, caio] = [(); 2].map(|()| actor(workspace_id, &["finance:access"]));
        let [bia_member, caio_member] = [&bia, &caio].map(|person| member(person.user_id()));
        let mut catalogs = Vec::new();
        for (name, kind, person) in [
            ("Empresa", BookKind::Business, Some(&bia_member)),
            ("Filial Secreta", BookKind::Business, Some(&caio_member)),
            ("Pessoal", BookKind::Personal, None),
        ] {
            let book = insert_book(pool, workspace_id, name, kind).await;
            let catalog = Catalog::for_book(workspace_id, book.id());
            insert_catalog(pool, &catalog.book).await.unwrap();
            if let Some(person) = person {
                grant(pool, &book, person.id).await;
            }
            catalogs.push(catalog);
        }
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, vec![bia_member, caio_member]);
        Self {
            app: crate::router(FinanceContext::new(pool.clone(), members)),
            consumer: DealConsumer::new(pool.clone()),
            pool: pool.clone(),
            ana,
            bia,
            caio,
            company: catalogs.remove(0),
            personal: catalogs.remove(1),
        }
    }

    fn closed(&self, deal_id: Uuid) -> OutboxEvent {
        let payload = json!({
            "deal_id": deal_id,
            "closing_id": Uuid::now_v7(),
            "closed_on": "2026-12-22",
            "sale_value_cents": 35_000_000,
            "fee_cents": 910_000,
            "fee_percentage": "2.6000",
            "parties": [{ "contact_id": Uuid::now_v7(), "role": "buyer" }],
        });
        OutboxEvent::new(self.ana.workspace_id(), DEAL_CLOSED, payload)
    }

    fn reopened(&self, closed: &OutboxEvent) -> OutboxEvent {
        let payload = json!({
            "deal_id": closed.payload["deal_id"],
            "closing_id": closed.payload["closing_id"],
        });
        OutboxEvent::new(self.ana.workspace_id(), DEAL_REOPENED, payload)
    }

    async fn deliver(&self, event: &OutboxEvent) {
        self.consumer.handle(event).await.unwrap();
    }

    async fn deliver_until_done(&self, event: &OutboxEvent) {
        while let Err(error) = self.consumer.handle(event).await {
            assert!(matches!(error, UseCaseError::Conflict(_)), "{error}");
        }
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

    async fn list(&self, who: &Actor, view: &str) -> Value {
        let uri = format!("/commissions?view={view}");
        let (status, body) = self.send(who, "GET", &uri, json!({})).await;
        assert_eq!(status, 200, "{body}");
        body
    }

    async fn new_commission(&self) -> (OutboxEvent, String) {
        let closed = self.closed(Uuid::now_v7());
        self.deliver(&closed).await;
        let id: Uuid =
            sqlx::query_scalar("SELECT id FROM finance.commissions WHERE closing_id = $1")
                .bind(Uuid::parse_str(closed.payload["closing_id"].as_str().unwrap()).unwrap())
                .fetch_one(&self.pool)
                .await
                .unwrap();
        (closed, format!("/commissions/{id}"))
    }

    fn confirmation(&self) -> Value {
        json!({
            "book": self.company.book.book_id,
            "category": self.company.category(EntryGroup::Income),
            "amount": 910_000,
            "date": "2026-12-30",
            "installments": 2,
        })
    }

    async fn confirm(&self, who: &Actor, commission: &str) -> (u16, Value) {
        let uri = format!("{commission}/confirmation");
        self.send(who, "POST", &uri, self.confirmation()).await
    }

    fn partner(&self, version: i32, percentage: &str) -> Value {
        json!({
            "version": version,
            "name": "Corretora Inventada",
            "creci": "12345-F",
            "creci_state": "GO",
            "percentage": percentage,
            "category": self.company.category(EntryGroup::Expense),
            "date": "2026-12-31",
        })
    }

    async fn shares(&self) -> Vec<(i64, String)> {
        sqlx::query_as(
            "SELECT amount_cents, status FROM finance.entries \
             WHERE origin = 'commission_share' AND deleted_at IS NULL ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn entries(&self) -> Vec<(Uuid, String, i32, Option<Uuid>)> {
        sqlx::query_as(
            "SELECT id, status, version, transfer_id FROM finance.entries \
             WHERE origin = 'commission' AND deleted_at IS NULL ORDER BY entry_date, id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn withdrawal(&self) -> Value {
        let entry = json!({
            "action_id": Uuid::now_v7(),
            "date": "2026-12-30",
            "description": "Retirada Secreta",
            "category": self.personal.category(EntryGroup::Expense),
            "payment_method": "pix",
            "amount": 455_000,
            "status": "pending",
            "frequency": "once",
        });
        let uri = format!("/books/{}/entries", self.personal.book.book_id);
        let (status, body) = self.send(&self.ana, "POST", &uri, entry).await;
        assert_eq!(status, 201, "{body}");
        body["data"][0]["id"].clone()
    }

    fn pair(&self, entry: Uuid, counterpart: &Value) -> Value {
        json!({
            "entry": { "id": entry, "book": self.company.book.book_id, "version": 1 },
            "counterpart": { "id": counterpart, "book": self.personal.book.book_id, "version": 1 },
        })
    }
}

#[sqlx::test(migrations = false)]
async fn a_commission_is_reviewed_confirmed_and_read_back(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, uri) = scene.new_commission().await;
    let listed = scene.list(&scene.bia, "to_review").await;
    assert_eq!(listed["counts"], json!({ "to_review": 1, "issues": 0 }));
    let row = &listed["data"][0];
    assert_eq!(row["deal"]["property_title"], Value::Null);
    assert_eq!(row["closed_on"], "2026-12-22");
    assert_eq!(row["fee_percentage"], "2.6000");
    assert_eq!(
        (&row["fee"], &row["amount"]),
        (&json!(910_000), &Value::Null)
    );

    for step in ["discard", "restore"] {
        let step = format!("{uri}/{step}");
        assert_eq!(
            scene.send(&scene.bia, "POST", &step, json!({})).await.0,
            200
        );
        let (status, again) = scene.send(&scene.ana, "POST", &step, json!({})).await;
        assert_eq!(status, 409);
        assert_eq!(again["error"]["code"], "refused");
        assert_eq!(again["error"]["message"], "Esta comissão já foi revisada.");
    }
    let confirm = format!("{uri}/confirmation");
    for (field, change) in [
        ("date", json!({ "date": null })),
        ("installments", json!({ "installments": null })),
        ("amount", json!({ "amount": 0 })),
        ("parts", json!({ "parts": [] })),
        (
            "parts[0].amount",
            json!({ "date": null, "installments": null, "parts": [{ "date": "2026-12-30", "amount": 0 }] }),
        ),
        (
            "accepts_difference",
            json!({ "date": null, "installments": null, "parts": [{ "date": "2026-12-30", "amount": 1 }] }),
        ),
    ] {
        let mut body = scene.confirmation();
        body.as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        let (status, refused) = scene.send(&scene.bia, "POST", &confirm, body).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    let (status, confirmed) = scene.confirm(&scene.bia, &uri).await;
    assert_eq!(status, 200, "{confirmed}");
    assert_eq!(confirmed["data"]["status"], "confirmed");
    assert_eq!(confirmed["data"]["book"]["name"], "Empresa");
    assert_eq!(
        confirmed["data"]["entries"],
        json!({ "settled_count": 0, "pending_count": 2, "received": 0, "pending": 910_000 })
    );
    assert_eq!(scene.confirm(&scene.bia, &uri).await, (200, confirmed));
    assert_eq!(scene.confirm(&scene.ana, &uri).await.0, 409);
    assert_eq!(scene.entries().await.len(), 2);
    assert_eq!(
        scene.list(&scene.bia, "to_review").await["meta"]["total"],
        0
    );
    assert_eq!(
        scene.list(&scene.bia, "confirmed").await["meta"]["total"],
        1
    );
}

#[sqlx::test(migrations = false)]
async fn an_income_like_an_installment_is_asked_about_only_to_who_reads_the_book(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let income = async |catalog: &Catalog, description: &str| {
        let entry = json!({
            "action_id": Uuid::now_v7(),
            "date": "2026-12-20",
            "description": description,
            "category": catalog.category(EntryGroup::Income),
            "payment_method": "pix",
            "amount": 455_000,
            "status": "settled",
            "frequency": "once",
        });
        let uri = format!("/books/{}/entries", catalog.book.book_id);
        let (status, body) = scene.send(&scene.ana, "POST", &uri, entry).await;
        assert_eq!(status, 201, "{body}");
        body["data"][0]["id"].clone()
    };
    income(&scene.personal, "Pix Secreto").await;
    let (_, first) = scene.new_commission().await;
    let (status, confirmed) = scene.confirm(&scene.bia, &first).await;
    assert_eq!(status, 200, "{confirmed}");

    let id = income(&scene.company, "Pix Inventado").await;
    let (_, uri) = scene.new_commission().await;
    let before = scene.entries().await;
    let (status, asked) = scene.confirm(&scene.bia, &uri).await;
    assert_eq!(status, 409);
    let message = "Já existe uma receita deste valor no livro. \
                   Confira se é o dinheiro desta comissão antes de confirmar.";
    assert_eq!(
        asked["error"],
        json!({
            "code": "similar_income",
            "message": message,
            "field": null,
            "similar_income": {
                "id": id,
                "book_id": scene.company.book.book_id,
                "amount": 455_000,
                "date": "2026-12-20",
                "description": "Pix Inventado",
                "status": "settled",
                "count": 1,
            },
        })
    );
    let awaited = "UPDATE finance.entries SET status = 'pending' WHERE description = $1";
    sqlx::query(awaited)
        .bind("Pix Inventado")
        .execute(&pool)
        .await
        .unwrap();
    let (status, asked) = scene.confirm(&scene.bia, &uri).await;
    assert_eq!(status, 409);
    let similar = &asked["error"]["similar_income"];
    assert_eq!(
        (&similar["id"], &similar["status"]),
        (&id, &json!("pending"))
    );
    let (status, refused) = scene.confirm(&scene.caio, &uri).await;
    assert_eq!(status, 404);
    assert_eq!(refused["error"]["similar_income"], Value::Null);
    assert_eq!(scene.entries().await, before);

    let mut body = scene.confirmation();
    body["similar_income_id"] = id;
    let confirm = format!("{uri}/confirmation");
    let (status, done) = scene.send(&scene.bia, "POST", &confirm, body).await;
    assert_eq!(status, 200, "{done}");
    assert_eq!(scene.confirm(&scene.bia, &uri).await, (200, done));
    assert_eq!(scene.entries().await.len(), before.len() + 2);
}

#[sqlx::test(migrations = false)]
async fn a_review_after_the_deal_was_reopened_says_so_and_saves_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for before in ["", "discard", "confirmation"] {
        let (closed, uri) = scene.new_commission().await;
        match before {
            "" => {}
            "discard" => {
                let step = format!("{uri}/discard");
                let (status, _) = scene.send(&scene.bia, "POST", &step, json!({})).await;
                assert_eq!(status, 200);
            }
            _ => assert_eq!(scene.confirm(&scene.bia, &uri).await.0, 200),
        }
        scene.deliver(&scene.reopened(&closed)).await;
        let entries = scene.entries().await;

        let discard = format!("{uri}/discard");
        let restore = format!("{uri}/restore");
        let resolution = format!("{uri}/resolution");
        let reopened = "O negócio foi reaberto, e esta comissão não pode mais ser revisada.";
        for ((status, refused), message) in [
            (scene.confirm(&scene.ana, &uri).await, reopened),
            (
                scene.send(&scene.ana, "POST", &discard, json!({})).await,
                reopened,
            ),
            (
                scene.send(&scene.ana, "POST", &restore, json!({})).await,
                reopened,
            ),
            (
                scene.send(&scene.ana, "POST", &resolution, json!({})).await,
                "Esta comissão já foi revisada.",
            ),
        ] {
            assert_eq!(status, 409, "{before}");
            assert_eq!(refused["error"]["code"], "refused");
            assert_eq!(refused["error"]["message"], message, "{before}");
        }
        assert_eq!(scene.entries().await, entries);
    }
}

#[sqlx::test(migrations = false)]
async fn who_cannot_open_the_book_learns_nothing_of_a_confirmed_commission(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (closed, uri) = scene.new_commission().await;
    scene.confirm(&scene.bia, &uri).await;
    let entry = scene.entries().await[0].0;
    let settle = json!({ "date": "2026-12-23", "version": 1 });
    let entry_uri = format!(
        "/books/{}/entries/{entry}/settlement",
        scene.company.book.book_id
    );
    let (status, body) = scene.send(&scene.bia, "POST", &entry_uri, settle).await;
    assert_eq!(status, 200, "{body}");
    scene.deliver(&scene.reopened(&closed)).await;
    let deal_id = Uuid::parse_str(closed.payload["deal_id"].as_str().unwrap()).unwrap();
    scene.deliver(&scene.closed(deal_id)).await;

    let seen = scene.list(&scene.bia, "issues").await;
    assert_eq!(seen["counts"], json!({ "to_review": 1, "issues": 1 }));
    assert_eq!(seen["data"][0]["issue_reason"], "received");
    assert_eq!(seen["data"][0]["entries"]["received"], 455_000);
    assert_eq!(
        scene.list(&scene.bia, "to_review").await["data"][0]["has_other_issue"],
        true
    );

    for view in ["to_review", "issues", "confirmed", "closed"] {
        let hidden = scene.list(&scene.caio, view).await;
        assert_eq!(hidden["counts"], json!({ "to_review": 1, "issues": 0 }));
        assert_eq!(hidden["meta"]["total"], u64::from(view == "to_review"));
        assert!(!hidden.to_string().contains("Empresa"));
    }
    assert_eq!(
        scene.list(&scene.caio, "to_review").await["data"][0]["has_other_issue"],
        false
    );
    let stranger = owner(Uuid::now_v7());
    assert_eq!(scene.list(&stranger, "to_review").await["meta"]["total"], 0);
    let nobody = format!("/commissions/{}/resolution", Uuid::now_v7());
    for step in ["discard", "restore", "resolution"] {
        for who in [&scene.caio, &stranger] {
            let real = scene
                .send(who, "POST", &format!("{uri}/{step}"), json!({}))
                .await;
            let unknown = scene.send(who, "POST", &nobody, json!({})).await;
            assert_eq!(real.0, 404);
            assert_eq!(real, unknown);
        }
    }
    assert_eq!(scene.confirm(&scene.caio, &uri).await.0, 404);

    let resolution = format!("{uri}/resolution");
    let (status, _) = scene.send(&scene.bia, "POST", &resolution, json!({})).await;
    assert_eq!(status, 200);
    for (who, is_told) in [(&scene.bia, true), (&scene.caio, false)] {
        let waiting = scene.list(who, "to_review").await;
        assert_eq!(waiting["data"][0]["has_other_issue"], is_told);
    }
    sqlx::query("UPDATE finance.entries SET deleted_at = now() WHERE id = $1")
        .bind(entry)
        .execute(&pool)
        .await
        .unwrap();
    let waiting = scene.list(&scene.bia, "to_review").await;
    assert_eq!(waiting["data"][0]["has_other_issue"], false);
}

#[sqlx::test(migrations = false)]
async fn a_paired_installment_keeps_everything_and_opens_an_issue_the_person_resolves(
    pool: PgPool,
) {
    let scene = Scene::new(&pool).await;
    let (closed, uri) = scene.new_commission().await;
    scene.confirm(&scene.bia, &uri).await;
    let counterpart = scene.withdrawal().await;
    let first = scene.entries().await[0].0;
    let pair = scene.pair(first, &counterpart);
    let (status, transfer) = scene.send(&scene.ana, "POST", "/pairs", pair).await;
    assert!(status < 300, "{transfer}");
    let before = scene.entries().await;
    for _ in 0..2 {
        scene.deliver(&scene.reopened(&closed)).await;
        assert_eq!(scene.entries().await, before);
    }
    let listed = scene.list(&scene.bia, "issues").await;
    assert_eq!(listed["data"][0]["issue_reason"], "transfer");
    assert_eq!(listed["data"][0]["entries"]["received"], 0);
    for hidden in [
        "Pessoal",
        "Secreta",
        &scene.personal.book.book_id.to_string(),
    ] {
        assert!(!listed.to_string().contains(hidden), "{hidden}");
    }

    let transfer = &transfer["data"];
    let unpair = format!(
        "/transfers/{}/pair?version={}",
        transfer["id"].as_str().unwrap(),
        transfer["version"].as_str().unwrap()
    );
    let (status, body) = scene.send(&scene.ana, "DELETE", &unpair, json!({})).await;
    assert!(status < 300, "{body}");
    assert!(scene.entries().await.iter().all(|entry| entry.3.is_none()));
    let resolve = format!("{uri}/resolution");
    let (status, resolved) = scene.send(&scene.bia, "POST", &resolve, json!({})).await;
    assert_eq!(
        (status, &resolved["data"]["status"]),
        (200, &json!("resolved"))
    );
    assert_eq!(scene.list(&scene.bia, "issues").await["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_pairing_that_commits_during_the_reopening_is_seen_under_the_lock(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (closed, uri) = scene.new_commission().await;
    scene.confirm(&scene.bia, &uri).await;
    let transfer_id = crate::test_support::insert_transfer(&pool, scene.ana.workspace_id()).await;
    let last = scene.entries().await[1].0;
    let mut pairing = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.entries SET transfer_id = $1, version = version + 1 WHERE id = $2")
        .bind(transfer_id)
        .bind(last)
        .execute(&mut *pairing)
        .await
        .unwrap();
    let event = scene.reopened(&closed);
    let finish = async {
        while !is_waiting(&pool).await {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        pairing.commit().await.unwrap();
    };
    let (delivered, ()) = tokio::join!(scene.consumer.handle(&event), finish);
    assert!(matches!(delivered, Err(UseCaseError::Conflict(_))));
    let kept = scene.entries().await;
    assert!(kept.iter().all(|entry| entry.1 == "pending"));
    assert_eq!(
        scene.list(&scene.bia, "confirmed").await["meta"]["total"],
        1
    );
    scene.deliver(&event).await;
    assert_eq!(scene.entries().await, kept);
    let listed = scene.list(&scene.bia, "issues").await;
    assert_eq!(listed["data"][0]["issue_reason"], "transfer");
}

async fn is_waiting(pool: &PgPool) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
         WHERE datname = current_database() AND wait_event_type = 'Lock')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn pairing_and_reopening_at_once_end_in_one_of_the_two_whole_states(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for _ in 0..12 {
        let (closed, uri) = scene.new_commission().await;
        scene.confirm(&scene.bia, &uri).await;
        let id = Uuid::parse_str(uri.rsplit('/').next().unwrap()).unwrap();
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM finance.entries WHERE origin_id = $1 ORDER BY entry_date",
        )
        .bind(id)
        .fetch_all(&pool)
        .await
        .unwrap();
        let counterpart = scene.withdrawal().await;
        let pair = scene.pair(ids[0], &counterpart);
        let event = scene.reopened(&closed);
        let ((paired, _), ()) = tokio::join!(
            scene.send(&scene.ana, "POST", "/pairs", pair),
            scene.deliver_until_done(&event)
        );
        let status: String =
            sqlx::query_scalar("SELECT status FROM finance.commissions WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let entries = scene.entries().await;
        let entries: Vec<_> = entries
            .iter()
            .filter(|entry| ids.contains(&entry.0))
            .collect();
        let (expected, entry_status) = match paired {
            200..300 => ("issue", "pending"),
            _ => ("reopened", "cancelled"),
        };
        assert_eq!(status, expected);
        assert!(entries.iter().all(|entry| entry.1 == entry_status));
        assert_eq!(entries.iter().any(|entry| entry.3.is_some()), paired < 300);
    }
}

#[sqlx::test(migrations = false)]
async fn receiving_and_reopening_at_once_end_in_one_of_the_two_whole_states(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for round in 0..24 {
        let (closed, uri) = scene.new_commission().await;
        scene.confirm(&scene.bia, &uri).await;
        let id = Uuid::parse_str(uri.rsplit('/').next().unwrap()).unwrap();
        let entries = "SELECT id, status FROM finance.entries WHERE origin_id = $1 \
                       ORDER BY entry_date";
        let created: Vec<(Uuid, String)> = sqlx::query_as(entries)
            .bind(id)
            .fetch_all(&pool)
            .await
            .unwrap();
        let settlement = format!(
            "/books/{}/entries/{}/settlement",
            scene.company.book.book_id,
            created[round % 2].0
        );
        let event = scene.reopened(&closed);
        let delay = Duration::from_millis(round as u64 % 6 * 3);
        let (before_settling, before_reopening) = match round % 4 {
            0 | 1 => (delay, Duration::ZERO),
            _ => (Duration::ZERO, delay),
        };
        let settle = async {
            tokio::time::sleep(before_settling).await;
            let body = json!({ "date": "2026-12-23", "version": 1 });
            scene.send(&scene.bia, "POST", &settlement, body).await
        };
        let reopen = async {
            tokio::time::sleep(before_reopening).await;
            scene.deliver_until_done(&event).await;
        };
        let ((settled, body), ()) = tokio::join!(settle, reopen);
        assert!([200, 409].contains(&settled), "{body}");
        let commission: (String, Option<String>) =
            sqlx::query_as("SELECT status, issue_reason FROM finance.commissions WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let ended: Vec<(Uuid, String)> = sqlx::query_as(entries)
            .bind(id)
            .fetch_all(&pool)
            .await
            .unwrap();
        let mut statuses = ended.iter().map(|(_, status)| status.as_str());
        if settled == 200 {
            assert_eq!(commission, ("issue".into(), Some("received".into())));
            assert_eq!(
                statuses
                    .clone()
                    .filter(|status| *status == "settled")
                    .count(),
                1
            );
            assert!(statuses.all(|status| status != "cancelled"));
        } else {
            assert_eq!(commission, ("reopened".into(), None));
            assert!(statuses.all(|status| status == "cancelled"));
        }
    }
}

#[sqlx::test(migrations = false)]
async fn confirming_and_reopening_at_once_never_leave_a_live_entry(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let mut confirmed = 0;
    for _ in 0..20 {
        let (closed, uri) = scene.new_commission().await;
        let event = scene.reopened(&closed);
        let (first, second, (), ()) = tokio::join!(
            scene.confirm(&scene.bia, &uri),
            scene.confirm(&scene.ana, &uri),
            scene.deliver_until_done(&event),
            scene.deliver_until_done(&event)
        );
        for (status, body) in [&first, &second] {
            assert!([200, 409].contains(status), "{body}");
        }
        assert!(first.0 != 200 || second.0 != 200);
        confirmed += usize::from(first.0 == 200 || second.0 == 200);
        scene.deliver(&closed).await;
    }
    let entries = scene.entries().await;
    assert_eq!(entries.len(), confirmed * 2);
    assert!(entries.iter().all(|entry| entry.1 == "cancelled"));
    let closed = scene.list(&scene.ana, "closed").await;
    assert_eq!(closed["meta"]["total"], 20);
    assert_eq!(closed["counts"], json!({ "to_review": 0, "issues": 0 }));
}

#[sqlx::test(migrations = false)]
async fn the_same_person_confirming_twice_at_once_creates_the_entries_once(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, uri) = scene.new_commission().await;
    let (first, second) = tokio::join!(
        scene.confirm(&scene.bia, &uri),
        scene.confirm(&scene.bia, &uri)
    );
    assert_eq!((first.0, second.0), (200, 200), "{first:?} {second:?}");
    assert_eq!(scene.entries().await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn closing_and_reopening_in_any_order_leave_at_most_one_commission(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for _ in 0..10 {
        let closed = scene.closed(Uuid::now_v7());
        let reopened = scene.reopened(&closed);
        tokio::join!(
            scene.deliver_until_done(&closed),
            scene.deliver_until_done(&reopened),
            scene.deliver_until_done(&closed)
        );
    }
    let early = scene.closed(Uuid::now_v7());
    scene.deliver(&scene.reopened(&early)).await;
    scene.deliver(&early).await;
    let listed = scene.list(&scene.ana, "to_review").await;
    assert_eq!(listed["meta"]["total"], 0);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.commissions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 11);
}

#[sqlx::test(migrations = false)]
async fn an_invalid_event_is_refused_without_its_amounts_and_a_zero_fee_creates_nothing(
    pool: PgPool,
) {
    let scene = Scene::new(&pool).await;
    for change in [
        json!({ "fee_cents": -987 }),
        json!({ "fee_cents": 35_000_987 }),
        json!({ "fee_percentage": "987x" }),
        json!({ "closed_on": "987" }),
        json!({ "closing_id": null }),
    ] {
        let mut event = scene.closed(Uuid::now_v7());
        let payload = event.payload.as_object_mut().unwrap();
        payload.extend(change.as_object().unwrap().clone());
        let error = scene.consumer.handle(&event).await.unwrap_err().to_string();
        assert!(error.contains("invalid deal.closed payload"), "{error}");
        assert!(!error.contains("987"), "{error}");
    }
    let mut free = scene.closed(Uuid::now_v7());
    free.payload["fee_cents"] = json!(0);
    free.payload["sale_value_cents"] = json!(0);
    scene.deliver(&free).await;
    assert_eq!(
        scene.list(&scene.ana, "to_review").await["meta"]["total"],
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_partner_is_recorded_passed_on_undone_and_removed(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, uri) = scene.new_commission().await;
    let (_, confirmed) = scene.confirm(&scene.bia, &uri).await;
    assert_eq!(confirmed["data"]["version"], 2);
    assert_eq!(confirmed["data"]["partner"], Value::Null);
    let partner = format!("{uri}/partner");
    for (field, change) in [
        ("name", json!({ "name": " " })),
        ("creci", json!({ "creci": "sem" })),
        ("creci_state", json!({ "creci_state": "" })),
        ("percentage", json!({ "percentage": "100.1" })),
        ("amount", json!({ "percentage": null })),
        ("amount", json!({ "amount": 5 })),
        ("amount", json!({ "percentage": null, "amount": 910_001 })),
        ("category", json!({ "category": Uuid::now_v7() })),
        (
            "category",
            json!({ "category": scene.company.category(EntryGroup::Income) }),
        ),
    ] {
        let mut body = scene.partner(2, "40");
        body.as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        let (status, refused) = scene.send(&scene.bia, "PUT", &partner, body).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    assert!(scene.shares().await.is_empty());

    let body = scene.partner(2, "33.3333");
    let (status, saved) = scene.send(&scene.bia, "PUT", &partner, body.clone()).await;
    assert_eq!(status, 200, "{saved}");
    let category = scene.company.category(EntryGroup::Expense);
    assert_eq!(
        saved["data"]["partner"],
        json!({
            "name": "Corretora Inventada", "creci": "12345-F", "creci_state": "GO",
            "percentage": "33.3333", "share": 303_333, "own": 606_667,
            "status": "pending", "date": "2026-12-31", "category": category,
        })
    );
    assert_eq!(saved["data"]["entries"], confirmed["data"]["entries"]);
    let again = scene.send(&scene.bia, "PUT", &partner, body).await;
    assert_eq!(again, (200, saved));
    let stale = scene.partner(2, "50");
    let (status, refused) = scene.send(&scene.ana, "PUT", &partner, stale).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("conflict"))
    );

    let of_commission = format!(
        "/books/{}/entries?commission={}",
        scene.company.book.book_id,
        uri.rsplit('/').next().unwrap()
    );
    let (_, listed) = scene
        .send(&scene.bia, "GET", &of_commission, json!({}))
        .await;
    assert_eq!(listed["meta"]["total"], 3);
    let entries = listed["data"].as_array().unwrap();
    let share = entries
        .iter()
        .find(|entry| entry["origin"] == "commission_share")
        .unwrap();
    assert_eq!(share["is_linked"], true);
    assert!(!listed.to_string().contains("Inventada"));

    let settlement = format!("{partner}/settlement");
    let body = json!({ "version": 3, "date": "2026-12-28", "account": scene.company.account });
    for _ in 0..2 {
        let (status, done) = scene
            .send(&scene.bia, "POST", &settlement, body.clone())
            .await;
        assert_eq!(status, 200, "{done}");
        assert_eq!(done["data"]["version"], 4);
        assert_eq!(done["data"]["partner"]["status"], "settled");
        assert_eq!(done["data"]["partner"]["date"], "2026-12-28");
    }
    let remove = format!("{partner}?version=4");
    let (status, refused) = scene.send(&scene.bia, "DELETE", &remove, json!({})).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    let undo = format!("{settlement}?version=4");
    let (status, undone) = scene.send(&scene.bia, "DELETE", &undo, json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(undone["data"]["partner"]["date"], "2026-12-31");
    assert_eq!(
        scene.shares().await,
        vec![(303_333, String::from("pending"))]
    );
    for uri in [&partner, &settlement] {
        let (status, _) = scene.send(&scene.bia, "DELETE", uri, json!({})).await;
        assert_eq!(status, 422, "no version");
    }
    let remove = format!("{partner}?version=5");
    for _ in 0..2 {
        let (status, removed) = scene.send(&scene.bia, "DELETE", &remove, json!({})).await;
        assert_eq!(status, 200, "{removed}");
        assert_eq!(removed["data"]["partner"], Value::Null);
    }
    assert!(scene.shares().await.is_empty());
    let kept: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.commissions \
         WHERE num_nonnulls(partner_name, partner_creci, partner_creci_state) > 0",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, 0);
}

#[sqlx::test(migrations = false)]
async fn who_cannot_open_the_book_neither_sees_nor_changes_the_partner(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, uri) = scene.new_commission().await;
    scene.confirm(&scene.bia, &uri).await;
    let partner = format!("{uri}/partner");
    let body = scene.partner(2, "40");
    let (status, _) = scene.send(&scene.bia, "PUT", &partner, body.clone()).await;
    assert_eq!(status, 200);
    let before = scene.shares().await;
    let stranger = owner(Uuid::now_v7());
    let no_finance = actor(scene.ana.workspace_id(), &["customer:read"]);
    let settle = json!({ "version": 3, "date": "2026-12-28" });
    let settlement = format!("{partner}/settlement");
    for (who, expected) in [(&scene.caio, 404), (&stranger, 404), (&no_finance, 403)] {
        for (method, uri, body) in [
            ("PUT", partner.clone(), body.clone()),
            ("DELETE", format!("{partner}?version=3"), json!({})),
            ("POST", settlement.clone(), settle.clone()),
            ("DELETE", format!("{settlement}?version=3"), json!({})),
        ] {
            let (status, refused) = scene.send(who, method, &uri, body).await;
            assert_eq!(status, expected, "{method} {uri}");
            assert!(!refused.to_string().contains("Inventada"));
        }
    }
    for view in ["to_review", "issues", "confirmed", "closed"] {
        let hidden = scene.list(&scene.caio, view).await;
        assert!(!hidden.to_string().contains("Inventada"), "{view}");
    }
    assert_eq!(scene.shares().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_share_passed_on_before_the_reopening_is_told_in_the_next_commission(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (closed, uri) = scene.new_commission().await;
    scene.confirm(&scene.bia, &uri).await;
    let partner = format!("{uri}/partner");
    let settlement = format!("{partner}/settlement");
    let undo = format!("{settlement}?version=6");
    let resolution = format!("{uri}/resolution");
    let settle = json!({ "version": 3, "date": "2026-12-28" });
    scene
        .send(&scene.bia, "PUT", &partner, scene.partner(2, "40"))
        .await;
    scene.send(&scene.bia, "POST", &settlement, settle).await;
    scene.deliver(&scene.reopened(&closed)).await;
    let deal_id = Uuid::parse_str(closed.payload["deal_id"].as_str().unwrap()).unwrap();
    scene.deliver(&scene.closed(deal_id)).await;
    for (method, uri, is_told) in [("POST", &resolution, true), ("DELETE", &undo, false)] {
        let (status, body) = scene.send(&scene.bia, method, uri, json!({})).await;
        assert_eq!(status, 200, "{body}");
        let waiting = scene.list(&scene.bia, "to_review").await;
        assert_eq!(waiting["data"][0]["has_other_issue"], is_told, "{method}");
    }
}

#[sqlx::test(migrations = false)]
async fn changes_of_the_partner_at_once_never_leave_two_shares(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for _ in 0..12 {
        let (_, uri) = scene.new_commission().await;
        scene.confirm(&scene.bia, &uri).await;
        let partner = format!("{uri}/partner");
        let send = |who, percentage| scene.send(who, "PUT", &partner, scene.partner(2, percentage));
        let before = scene.shares().await.len();
        let (same, repeated, other) = tokio::join!(
            send(&scene.bia, "40"),
            send(&scene.bia, "40"),
            send(&scene.ana, "50")
        );
        assert_eq!(same.0, repeated.0, "{same:?} {repeated:?}");
        let mut answers = [same.0, other.0];
        answers.sort_unstable();
        assert_eq!(answers, [200, 409], "{same:?} {other:?}");
        assert_eq!(scene.shares().await.len(), before + 1);
    }
}

#[sqlx::test(migrations = false)]
async fn passing_on_and_reopening_at_once_end_in_one_of_the_two_whole_states(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for round in 0..16 {
        let (closed, uri) = scene.new_commission().await;
        scene.confirm(&scene.bia, &uri).await;
        let partner = format!("{uri}/partner");
        let body = scene.partner(2, "40");
        scene.send(&scene.bia, "PUT", &partner, body).await;
        let settlement = format!("{partner}/settlement");
        let body = json!({ "version": 3, "date": "2026-12-28" });
        let event = scene.reopened(&closed);
        let delay = Duration::from_millis(round % 4 * 3);
        let ((settled, answer), ()) =
            tokio::join!(scene.send(&scene.bia, "POST", &settlement, body), async {
                tokio::time::sleep(delay).await;
                scene.deliver_until_done(&event).await;
            });
        assert!([200, 409].contains(&settled), "{answer}");
        let id = Uuid::parse_str(uri.rsplit('/').next().unwrap()).unwrap();
        let ended: (String, Option<String>) =
            sqlx::query_as("SELECT status, issue_reason FROM finance.commissions WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let statuses: Vec<String> =
            sqlx::query_scalar("SELECT DISTINCT status FROM finance.entries WHERE origin_id = $1")
                .bind(id)
                .fetch_all(&pool)
                .await
                .unwrap();
        if settled == 200 {
            assert_eq!(ended, ("issue".into(), Some("passed_on".into())));
            assert!(!statuses.contains(&"cancelled".into()));
        } else {
            assert_eq!(ended, ("reopened".into(), None));
            assert_eq!(statuses, ["cancelled"]);
        }
    }
}
