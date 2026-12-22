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
use crate::test_support::fictional_year::{FictionalYear, expected_table, reais};
use crate::test_support::{actor, grant, member, owner};

async fn send(
    app: &Router,
    who: &Actor,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let app = app.clone().layer(Extension(who.clone()));
    let response = app.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn app(pool: &PgPool) -> Router {
    let members = Arc::new(InMemoryFinanceMembers::default());
    crate::router(FinanceContext::new(pool.clone(), members))
}

fn uri(book: &Book) -> String {
    format!("/finance/books/{}/budgets", book.id())
}

fn body(category: Uuid, year: i32, month: u8, amount: i64) -> Value {
    json!({ "category": category, "year": year, "month": month, "amount": amount })
}

async fn month(app: &Router, who: &Actor, book: &Book, year: i32, month: u8) -> Value {
    let uri = format!("{}?year={year}&month={month}", uri(book));
    let (status, mut body) = send(app, who, "GET", &uri, None).await;
    assert_eq!(status, 200, "{body}");
    body["data"].take()
}

fn line<'a>(shown: &'a Value, name: &str) -> &'a Value {
    let mut lines = shown["budgets"].as_array().unwrap().iter();
    lines.find(|line| line["spending"]["name"] == name).unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_goals_match_the_table_of_the_fictional_year(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let app = app(&pool);
    for (book, category, amount) in [
        (&year.business, "Marketing", 125_000),
        (&year.business, "Administrativo", 65_000),
        (&year.personal, "Essencial", 250_000),
    ] {
        let goal = body(book.category(category), 2025, 1, amount);
        let (status, saved) = send(&app, &year.owner, "POST", &uri(&book.book), Some(goal)).await;
        assert_eq!(status, 201, "{saved}");
        if category == "Essencial" {
            let id = saved["data"]["id"].as_str().unwrap();
            let change = json!({ "version": 1, "year": 2025, "month": 12, "amount": 260_000 });
            let uri = format!("{}/{id}", uri(&book.book));
            let (status, _) = send(&app, &year.owner, "PUT", &uri, Some(change)).await;
            assert_eq!(status, 200);
        }
    }
    for row in expected_table("Rule 8: budgets", 0) {
        let [category, period, spent, percentage, state] = row[..] else {
            panic!("{row:?}");
        };
        let book = match category {
            "Essencial" => &year.personal.book,
            _ => &year.business.book,
        };
        let number = period.split_once('/').unwrap().0.parse().unwrap();
        let shown = month(&app, &year.owner, book, 2025, number).await;
        let line = line(&shown, category);
        assert_eq!(line["spending"]["counted"], reais(spent), "{row:?}");
        let shown = line["percentage"].as_str().unwrap().replace('.', ",");
        assert_eq!(format!("{shown}%"), percentage, "{row:?}");
        let (state, excess) = state.split_once(", by ").unwrap_or((state, "0,00"));
        let status = match state {
            "Dentro da meta" => "within_limit",
            "Atenção" => "attention",
            "Estourou" => "exceeded",
            _ => panic!("{state}"),
        };
        assert_eq!(line["status"], status, "{row:?}");
        let remaining = line["remaining"].as_i64().unwrap();
        assert_eq!((-remaining).max(0), reais(excess), "{row:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_goal_is_defined_changed_ended_and_defined_again(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let app = app(&pool);
    let book = &year.business.book;
    let marketing = year.business.category("Marketing");
    let base = uri(book);
    let before = month(&app, &year.owner, book, 2025, 8).await;
    assert_eq!(before["budgets"], json!([]));
    assert_eq!(
        [&before["amount"], &before["counted"]],
        [&json!(0), &json!(0)]
    );
    let without = before["without_budget"].as_array().unwrap();
    assert!(without.iter().any(|line| line["name"] == "Marketing"));

    let mut goal = body(marketing, 2025, 8, 100_000);
    goal["external_reference"] = json!("Metas!B7");
    let (status, saved) = send(&app, &year.owner, "POST", &base, Some(goal.clone())).await;
    assert_eq!(status, 201);
    let expected = json!({
        "id": saved["data"]["id"],
        "category_id": marketing,
        "external_reference": "Metas!B7",
        "version": 1,
    });
    assert_eq!(saved["data"], expected);
    let repeated = send(&app, &year.owner, "POST", &base, Some(goal)).await;
    assert_eq!(repeated, (201, saved.clone()));
    let another = body(marketing, 2025, 9, 1);
    let refused = send(&app, &year.owner, "POST", &base, Some(another)).await;
    assert_eq!(refused.0, 409);

    let shown = month(&app, &year.owner, book, 2025, 8).await;
    assert_eq!(shown["amount"], 100_000);
    assert_eq!(shown["counted"], 140_000);
    let line_shown = line(&shown, "Marketing");
    assert_eq!(line_shown["budget"], expected);
    assert_eq!(line_shown["remaining"], -40_000);
    let without = shown["without_budget"].as_array().unwrap();
    assert!(without.iter().all(|line| line["name"] != "Marketing"));

    let one = format!("{base}/{}", saved["data"]["id"].as_str().unwrap());
    let change =
        |version: i32| json!({ "version": version, "year": 2025, "month": 10, "amount": 5 });
    for (version, status) in [(2, 409), (1, 200), (1, 409)] {
        let changed = send(&app, &year.owner, "PUT", &one, Some(change(version))).await;
        assert_eq!(changed.0, status);
    }
    for (number, next) in [(8, json!("2025-10")), (10, Value::Null)] {
        let shown = month(&app, &year.owner, book, 2025, number).await;
        assert_eq!(line(&shown, "Marketing")["next_change_month"], next);
    }
    for (query, status) in [
        ("?version=1&year=2025&month=9", 409),
        ("?year=2025&month=9", 422),
        ("?version=2&year=2025&month=13", 422),
        ("?version=2&year=2025&month=7", 404),
        ("?version=2&year=2025&month=9", 200),
        ("?version=3&year=2025&month=9", 404),
    ] {
        let removed = send(&app, &year.owner, "DELETE", &format!("{one}{query}"), None).await;
        assert_eq!(removed.0, status, "{query}");
    }
    for (number, goals) in [(7, 0), (8, 1), (9, 0), (10, 0), (12, 0)] {
        let shown = month(&app, &year.owner, book, 2025, number).await;
        assert_eq!(
            shown["budgets"].as_array().unwrap().len(),
            goals,
            "{number}"
        );
    }
    let again = body(marketing, 2025, 11, 7);
    let (status, again) = send(&app, &year.owner, "POST", &base, Some(again)).await;
    assert_eq!((status, &again["data"]["version"]), (201, &json!(4)));
    assert_eq!(again["data"]["external_reference"], "Metas!B7");

    let audited: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'action' FROM kernel.outbox \
         WHERE payload->>'entity' = 'finance.budget' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audited, ["created", "updated", "deleted", "updated"]);
}

#[sqlx::test(migrations = false)]
async fn invalid_goals_are_refused_on_their_field(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let app = app(&pool);
    let marketing = year.business.category("Marketing");
    let other_book = year.personal.category("Essencial");
    let investment = year.personal.category("Baixo risco");
    for (book, goal, field) in [
        (&year.business, body(marketing, 2025, 1, 0), "amount"),
        (&year.business, body(marketing, 2025, 13, 1), "month"),
        (&year.business, body(marketing, 1899, 1, 1), "year"),
        (&year.business, body(other_book, 2025, 1, 1), "category"),
        (&year.personal, body(investment, 2025, 1, 1), "category"),
    ] {
        let (status, refused) = send(&app, &year.owner, "POST", &uri(&book.book), Some(goal)).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    for query in ["?year=2025&month=0", "?year=2025"] {
        let uri = format!("{}{query}", uri(&year.business.book));
        assert_eq!(send(&app, &year.owner, "GET", &uri, None).await.0, 422);
    }
}

#[sqlx::test(migrations = false)]
async fn a_book_answers_only_who_can_open_it(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let workspace_id = year.owner.workspace_id();
    let bia = actor(workspace_id, &["finance:access"]);
    let person = member(bia.user_id());
    let members = Arc::new(InMemoryFinanceMembers::default());
    members.set(workspace_id, vec![person.clone()]);
    grant(&pool, &year.personal.book, person.id).await;
    let app = crate::router(FinanceContext::new(pool.clone(), members));
    let stranger = owner(Uuid::now_v7());
    let without_finance = actor(workspace_id, &["finance:manage"]);

    let marketing = body(year.business.category("Marketing"), 2025, 1, 5);
    let base = uri(&year.business.book);
    let (_, saved) = send(&app, &year.owner, "POST", &base, Some(marketing.clone())).await;
    let id = saved["data"]["id"].as_str().unwrap();
    let change = json!({ "version": 1, "year": 2025, "month": 1, "amount": 6 });
    for (method, path, body) in [
        ("GET", "?year=2025&month=1".into(), None),
        ("POST", String::new(), Some(marketing)),
        ("PUT", format!("/{id}"), Some(change.clone())),
        ("DELETE", format!("/{id}?version=1&year=2025&month=1"), None),
    ] {
        for (who, status) in [(&without_finance, 403), (&stranger, 404), (&bia, 404)] {
            let refused = send(&app, who, method, &format!("{base}{path}"), body.clone()).await;
            assert_eq!(refused.0, status, "{method} {path}");
        }
    }
    let through_own_book = format!("{}/{id}", uri(&year.personal.book));
    let refused = send(&app, &bia, "PUT", &through_own_book, Some(change)).await;
    assert_eq!(refused.0, 404);
    let shown = month(&app, &year.owner, &year.business.book, 2025, 1).await;
    assert_eq!(line(&shown, "Marketing")["amount"], 5);

    let essential = body(year.personal.category("Essencial"), 2025, 1, 5);
    let own = uri(&year.personal.book);
    assert_eq!(send(&app, &bia, "POST", &own, Some(essential)).await.0, 201);
}
