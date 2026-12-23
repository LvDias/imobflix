use axum::http::Request;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::infra::http::session::tests::{Browser, Reply};
use crate::test_support::{insert_user, person_events};

const EMAIL: &str = "ana@example.com";
const PASSWORD: &str = "senhalonga1!";
const URI: &str = "/me/security-events";

async fn signed_in(pool: &PgPool) -> Browser {
    let mut browser = Browser::new(pool);
    assert_eq!(browser.sign_in(EMAIL, PASSWORD).await.status, 200);
    browser
}

async fn rename_table(pool: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn who_has_no_account_reads_the_own_record_in_pages_newest_first(pool: PgPool) {
    insert_user(&pool, EMAIL, "62900000001").await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    assert_eq!(Browser::new(&pool).get(URI).await.status, 401);
    signed_in(&pool).await;
    signed_in(&pool).await;
    let mut bia = Browser::new(&pool);
    bia.sign_in("bia@example.com", PASSWORD).await;
    let mut ana = signed_in(&pool).await;

    let mut listed: Vec<Value> = Vec::new();
    for (page, length) in [(1, 2), (2, 1), (3, 0)] {
        let uri = format!("{URI}?per_page=2&page={page}");
        let reply = ana.send(Request::get(uri), None).await;
        assert_eq!(reply.body["meta"]["total"], 3);
        let events = reply.body["data"].as_array().unwrap();
        assert_eq!(events.len(), length);
        listed.extend(events.iter().cloned());
    }

    let current: Vec<&Value> = listed
        .iter()
        .map(|event| &event["is_current_session"])
        .collect();
    assert_eq!(current, [&json!(true), &json!(false), &json!(false)]);
    let times: Vec<&str> = listed
        .iter()
        .map(|event| event["occurred_at"].as_str().unwrap())
        .collect();
    assert!(times.is_sorted_by(|newer, older| newer >= older));
    for event in &listed {
        assert_eq!(event["event"], "session_started");
        assert_eq!(event["channel"], "web");
        assert_eq!(event.as_object().unwrap().len(), 5);
    }
    assert_eq!(bia.get(URI).await.body["meta"]["total"], 1);
    let refused = ana.get("/me/security-events?per_page=0").await;
    assert_eq!(refused.status, 422);
    assert_eq!(refused.body["error"]["field"], "per_page");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_event_that_cannot_be_written_undoes_the_change(pool: PgPool) {
    let ana = insert_user(&pool, EMAIL, "62900000001").await;
    let mut browser = signed_in(&pool).await;
    let sign_in = json!({ "email": EMAIL, "password": PASSWORD });
    let password = json!({ "current_password": PASSWORD, "password": "outrasenha2?" });
    let consent = json!({ "granted": true, "version": "0.1" });

    rename_table(&pool, "ALTER TABLE auth.person_events RENAME TO broken").await;
    for (method, uri, body) in [
        ("POST", "/sign-in", Some(sign_in)),
        ("PUT", "/password", Some(password)),
        ("PUT", "/marketing-consent", Some(consent)),
        ("DELETE", "/sessions", None),
        ("POST", "/sign-out", None),
    ] {
        let reply: Reply = browser.clone().write(method, uri, body).await;
        assert_eq!(reply.status, 500, "{method} {uri}");
    }
    rename_table(&pool, "ALTER TABLE auth.broken RENAME TO person_events").await;

    assert_eq!(browser.get("/sessions").await.body["meta"]["total"], 1);
    let consent = browser.get("/marketing-consent").await.body;
    assert_eq!(consent["data"]["granted"], false, "{consent}");
    assert_eq!(person_events(&pool, ana).await, ["session_started"]);
    signed_in(&pool).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn what_is_refused_or_changes_nothing_leaves_no_event(pool: PgPool) {
    let ana = insert_user(&pool, EMAIL, "62900000001").await;
    let mut browser = signed_in(&pool).await;

    let wrong = Browser::new(&pool).sign_in(EMAIL, "errada1!errada").await;
    assert_eq!(wrong.status, 401);
    let body = json!({ "current_password": "errada1!errada", "password": "outrasenha2?" });
    assert_eq!(
        browser.write("PUT", "/password", Some(body)).await.status,
        422
    );
    let body = json!({ "granted": false, "version": "0.1" });
    let unchanged = browser.write("PUT", "/marketing-consent", Some(body)).await;
    assert_eq!(unchanged.status, 200);

    assert_eq!(person_events(&pool, ana).await, ["session_started"]);
}
