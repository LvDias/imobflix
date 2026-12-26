use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::task::JoinSet;
use uuid::Uuid;

use super::*;
use crate::enterprise::value_objects::Role;
use crate::infra::crypto::AwsLcTotp;
use crate::infra::http::session::tests::{Browser, Reply};
use crate::test_support::{insert_member, insert_user, insert_workspace, person_events};

const EMAIL: &str = "ana@example.com";
const PASSWORD: &str = "senhalonga1!";

struct Enabled {
    user_id: Uuid,
    browser: Browser,
    secret: String,
    recovery_codes: Vec<String>,
    step: i64,
}

impl Enabled {
    fn next_code(&self) -> String {
        AwsLcTotp::code(&self.secret, self.step + 1)
    }
}

async fn post(browser: &mut Browser, uri: &str, body: Value) -> Reply {
    browser.write("POST", uri, Some(body)).await
}

async fn start(browser: &mut Browser) -> String {
    let reply = post(
        browser,
        "/two-factor",
        json!({ "current_password": PASSWORD }),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.body["data"]["secret"].as_str().unwrap().to_string()
}

async fn enable(pool: &PgPool) -> Enabled {
    shared_kernel::migrate(pool).await.unwrap();
    let user_id = insert_user(pool, EMAIL, "62900000001").await;
    let workspace_id = insert_workspace(pool, "52998224725").await;
    insert_member(pool, workspace_id, user_id, Role::Owner).await;
    let mut browser = Browser::new(pool);
    assert_eq!(browser.sign_in(EMAIL, PASSWORD).await.status, 200);
    let secret = start(&mut browser).await;
    let step = clock::now().unix_timestamp() / 30;
    let code = AwsLcTotp::code(&secret, step);
    let reply = post(&mut browser, "/two-factor/confirm", json!({ "code": code })).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    Enabled {
        user_id,
        browser,
        secret,
        recovery_codes: serde_json::from_value(reply.body["data"]["recovery_codes"].clone())
            .unwrap(),
        step,
    }
}

async fn at_second_step(pool: &PgPool) -> Browser {
    let mut browser = Browser::new(pool);
    let reply = browser.sign_in(EMAIL, PASSWORD).await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body["data"]["status"], "second_step_required");
    browser
}

/// The ticket changes with the second it is given in.
async fn at_a_later_second_step(pool: &PgPool, first: &Browser) -> Browser {
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let later = at_second_step(pool).await;
    assert_ne!(later.cookie("second_step"), first.cookie("second_step"));
    later
}

async fn verify(browser: &mut Browser, code: &str) -> Reply {
    post(browser, "/sign-in/second-step", json!({ "code": code })).await
}

#[sqlx::test(migrations = "./migrations")]
async fn the_password_alone_opens_only_the_second_step(pool: PgPool) {
    let enabled = enable(&pool).await;
    let mut browser = Browser::new(&pool);

    let reply = browser.sign_in(EMAIL, PASSWORD).await;

    assert_eq!(
        reply.body,
        json!({ "data": { "status": "second_step_required" } })
    );
    assert_eq!(reply.set_cookies.len(), 1);
    assert!(reply.set_cookies[0].starts_with("__Host-second_step="));
    assert!(
        reply.set_cookies[0].ends_with("; Path=/; Max-Age=600; HttpOnly; Secure; SameSite=Lax")
    );
    assert_eq!(browser.get("/me").await.status, 401);

    let wrong = verify(&mut browser, "abc").await;
    assert_eq!(wrong.status, 422);
    assert_eq!(wrong.body["error"]["code"], "code_invalid");
    assert_eq!(wrong.body["error"]["field"], "code");
    assert!(browser.cookie("second_step").is_some());

    let verified = verify(&mut browser, &enabled.next_code()).await;
    assert_eq!(verified.status, 200);
    assert_eq!(
        verified.body,
        json!({ "data": { "recovery_codes_left": null } })
    );
    assert_eq!(verified.set_cookies.len(), 3);
    assert!(browser.cookie("second_step").is_none());
    assert_eq!(browser.get("/me").await.status, 200);

    let mut replay = at_second_step(&pool).await;
    assert_eq!(verify(&mut replay, &enabled.next_code()).await.status, 422);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_recovery_code_signs_in_once_and_reports_how_many_are_left(pool: PgPool) {
    let mut enabled = enable(&pool).await;
    let mut browser = at_second_step(&pool).await;
    let first = browser.clone();

    let verified = verify(&mut browser, &enabled.recovery_codes[0].to_uppercase()).await;

    assert_eq!(verified.body["data"]["recovery_codes_left"], 9);
    let status = enabled.browser.get("/two-factor").await;
    assert_eq!(
        status.body,
        json!({ "data": { "enabled": true, "recovery_codes_left": 9 } })
    );
    let mut again = at_a_later_second_step(&pool, &first).await;
    assert_eq!(
        verify(&mut again, &enabled.recovery_codes[0]).await.status,
        422
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_last_recovery_code_enters_again_only_in_the_attempt_that_used_it(pool: PgPool) {
    let mut enabled = enable(&pool).await;
    let last = enabled.recovery_codes[0].clone();
    let mut answered = at_second_step(&pool).await;
    let mut unanswered = answered.clone();
    for code in &enabled.recovery_codes[1..] {
        let mut other = answered.clone();
        assert_eq!(verify(&mut other, code).await.status, 200);
    }

    let first = verify(&mut answered, &last).await;
    let repeated = verify(&mut unanswered.clone(), &last).await;

    for reply in [&first, &repeated] {
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body["data"]["recovery_codes_left"], 0);
    }
    let mut later = at_a_later_second_step(&pool, &unanswered).await;
    assert_eq!(verify(&mut later, &last).await.status, 422);
    let body = json!({ "current_password": PASSWORD, "code": last });
    let disable = post(&mut enabled.browser, "/two-factor/disable", body).await;
    assert_eq!(disable.status, 422);

    sqlx::query("UPDATE auth.users SET password_hash = 'fake:outrasenha1!'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(verify(&mut unanswered, &last).await.status, 401);
}

#[sqlx::test(migrations = "./migrations")]
async fn parallel_sends_of_one_attempt_use_one_recovery_code(pool: PgPool) {
    let enabled = enable(&pool).await;
    let browser = at_second_step(&pool).await;
    let mut attempts = JoinSet::new();
    for _ in 0..4 {
        let mut browser = browser.clone();
        let code = enabled.recovery_codes[0].clone();
        attempts.spawn(async move {
            let reply = verify(&mut browser, &code).await;
            (
                reply.status,
                reply.body["data"]["recovery_codes_left"].clone(),
            )
        });
    }

    for (status, left) in attempts.join_all().await {
        assert_eq!((status, left), (200, json!(9)));
    }

    let used: i64 =
        sqlx::query_scalar("SELECT count(*) FROM auth.recovery_codes WHERE used_at IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(used, 1);
    let events = person_events(&pool, enabled.user_id).await;
    let used = events.iter().filter(|event| *event == "recovery_code_used");
    assert_eq!(used.count(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn parallel_uses_of_one_app_code_open_one_session(pool: PgPool) {
    let enabled = enable(&pool).await;
    let browser = at_second_step(&pool).await;
    let mut attempts = JoinSet::new();
    for _ in 0..4 {
        let mut browser = browser.clone();
        let code = enabled.next_code();
        attempts.spawn(async move { verify(&mut browser, &code).await.status });
    }

    let statuses = attempts.join_all().await;

    let entered = statuses.iter().filter(|status| **status == 200).count();
    assert_eq!(entered, 1, "{statuses:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_codes_are_limited_per_account_across_browsers(pool: PgPool) {
    let enabled = enable(&pool).await;
    let browser = at_second_step(&pool).await;
    let mut attempts = JoinSet::new();
    for host in 0..20 {
        let mut browser = browser.clone();
        browser.ip = [192, 0, 2, host];
        attempts.spawn(async move { verify(&mut browser, "abc").await });
    }
    let replies = attempts.join_all().await;
    let count = |status| replies.iter().filter(|r| r.status == status).count();

    assert_eq!((count(422), count(429)), (5, 15));
    assert!(replies.iter().all(|r| r.retry_after == (r.status == 429)));
    let mut other = at_second_step(&pool).await;
    assert_eq!(verify(&mut other, &enabled.next_code()).await.status, 429);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_second_step_dies_with_the_password_that_opened_it(pool: PgPool) {
    let enabled = enable(&pool).await;
    let mut browser = at_second_step(&pool).await;
    sqlx::query("UPDATE auth.users SET password_hash = 'fake:outrasenha1!'")
        .execute(&pool)
        .await
        .unwrap();

    let refused = verify(&mut browser, &enabled.next_code()).await;

    assert_eq!(refused.status, 401);
    assert!(browser.cookie("second_step").is_none());
    let mut directly = Browser::new(&pool);
    assert_eq!(
        verify(&mut directly, &enabled.next_code()).await.status,
        401
    );
    let reply = directly.sign_in(EMAIL, "outrasenha1!").await;
    assert_eq!(reply.body["data"]["status"], "second_step_required");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_wrong_password_is_422_and_keeps_the_session(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    insert_user(&pool, EMAIL, "62900000001").await;
    let mut browser = Browser::new(&pool);
    browser.sign_in(EMAIL, PASSWORD).await;

    for body in [json!({ "current_password": "errada1!errada" }), json!({})] {
        let refused = post(&mut browser, "/two-factor", body).await;
        assert_eq!(refused.status, 422);
        assert_eq!(refused.body["error"]["field"], "current_password");
    }

    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.two_factors")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    assert_eq!(browser.get("/me").await.status, 200);
    start(&mut browser).await;
    let mut other = Browser::new(&pool);
    let reply = other.sign_in(EMAIL, PASSWORD).await;
    assert_eq!(reply.body["data"]["status"], "signed_in");
}

#[sqlx::test(migrations = "./migrations")]
async fn turning_it_off_deletes_the_secret_and_frees_the_sign_in(pool: PgPool) {
    let mut enabled = enable(&pool).await;
    let mut pending = at_second_step(&pool).await;
    let conflict = post(
        &mut enabled.browser,
        "/two-factor",
        json!({ "current_password": PASSWORD }),
    )
    .await;
    assert_eq!(conflict.status, 409);

    let code = enabled.next_code();
    let mut refused = Vec::new();
    for (password, code) in [("errada1!errada", code.as_str()), (PASSWORD, "abc")] {
        let body = json!({ "current_password": password, "code": code });
        let reply = post(&mut enabled.browser, "/two-factor/disable", body).await;
        refused.push((reply.status, reply.body));
    }
    assert_eq!(refused[0].0, 422);
    assert_eq!(refused[0].1["error"]["field"], Value::Null);
    assert_eq!(refused[0], refused[1]);

    let body = json!({ "current_password": PASSWORD, "code": enabled.recovery_codes[1] });
    let disabled = post(&mut enabled.browser, "/two-factor/disable", body).await;

    assert_eq!(
        disabled.body,
        json!({ "data": { "enabled": false, "recovery_codes_left": 0 } })
    );
    let rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM auth.two_factors) + (SELECT count(*) FROM auth.recovery_codes)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 0);
    assert_eq!(verify(&mut pending, &code).await.status, 401);
    let reply = Browser::new(&pool).sign_in(EMAIL, PASSWORD).await;
    assert_eq!(reply.body["data"]["status"], "signed_in");
}

#[sqlx::test(migrations = "./migrations")]
async fn one_person_never_touches_the_two_factor_of_another(pool: PgPool) {
    let enabled = enable(&pool).await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    let mut bia = Browser::new(&pool);
    bia.sign_in("bia@example.com", PASSWORD).await;

    let status = bia.get("/two-factor").await;
    assert_eq!(status.body["data"]["enabled"], false);
    for (uri, body) in [
        (
            "/two-factor/disable",
            json!({ "current_password": PASSWORD, "code": enabled.recovery_codes[0] }),
        ),
        (
            "/two-factor/confirm",
            json!({ "code": enabled.next_code() }),
        ),
    ] {
        assert_eq!(post(&mut bia, uri, body).await.status, 409, "{uri}");
    }
    start(&mut bia).await;
    let ana: bool = sqlx::query_scalar(
        "SELECT enabled_at IS NOT NULL FROM auth.two_factors WHERE user_id = $1",
    )
    .bind(enabled.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(ana);
}

#[sqlx::test(migrations = "./migrations")]
async fn signed_out_or_cross_site_requests_change_nothing(pool: PgPool) {
    let mut enabled = enable(&pool).await;
    let mut signed_out = Browser::new(&pool);
    assert_eq!(signed_out.get("/two-factor").await.status, 401);
    for uri in ["/two-factor", "/two-factor/confirm", "/two-factor/disable"] {
        assert_eq!(post(&mut signed_out, uri, json!({})).await.status, 401);
    }
    let mut pending = at_second_step(&pool).await;
    let valid = json!({ "code": enabled.next_code(), "current_password": PASSWORD });
    for (browser, uri) in [
        (&mut enabled.browser, "/two-factor/disable"),
        (&mut pending, "/sign-in/second-step"),
    ] {
        let request = axum::http::Request::post(uri).header("sec-fetch-site", "cross-site");
        assert_eq!(browser.send(request, Some(valid.clone())).await.status, 403);
    }
    let status = enabled.browser.get("/two-factor").await;
    assert_eq!(status.body["data"]["enabled"], true);
    assert_eq!(verify(&mut pending, &enabled.next_code()).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn secret_and_codes_are_in_no_table_and_changes_enter_the_record_of_the_person(pool: PgPool) {
    let mut enabled = enable(&pool).await;
    let mut browser = at_second_step(&pool).await;
    verify(&mut browser, &enabled.recovery_codes[0]).await;

    let mut dump: Vec<String> = Vec::new();
    for query in [
        "SELECT t::text || encode(encrypted_secret, 'escape') FROM auth.two_factors t",
        "SELECT t::text FROM auth.recovery_codes t",
        "SELECT t::text FROM auth.person_events t",
    ] {
        dump.extend(
            sqlx::query_scalar::<_, String>(query)
                .fetch_all(&pool)
                .await
                .unwrap(),
        );
    }
    let dump = dump.join("\n").to_lowercase();
    assert!(!dump.contains(&enabled.secret.to_lowercase()));
    for code in &enabled.recovery_codes {
        assert!(!dump.contains(code.as_str()));
        assert!(!dump.contains(&code.replace('-', "")));
    }

    let body = json!({ "current_password": PASSWORD, "code": enabled.next_code() });
    let disabled = post(&mut enabled.browser, "/two-factor/disable", body).await;
    assert_eq!(disabled.status, 200);
    let mut events = person_events(&pool, enabled.user_id).await;
    events.retain(|event| event != "session_started");
    assert_eq!(
        events,
        [
            "two_factor_enabled",
            "recovery_code_used",
            "two_factor_disabled"
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_codes_when_turning_it_off_share_the_limit_of_the_second_step(pool: PgPool) {
    let mut enabled = enable(&pool).await;
    for _ in 0..5 {
        let body = json!({ "current_password": PASSWORD, "code": "abc" });
        let reply = post(&mut enabled.browser, "/two-factor/disable", body).await;
        assert_eq!(reply.status, 422);
    }

    let body = json!({ "current_password": PASSWORD, "code": enabled.next_code() });
    let limited = post(&mut enabled.browser, "/two-factor/disable", body).await;
    assert_eq!((limited.status, limited.retry_after), (429, true));
    let mut pending = at_second_step(&pool).await;
    let limited = verify(&mut pending, &enabled.next_code()).await;
    assert_eq!((limited.status, limited.retry_after), (429, true));
    let status = enabled.browser.get("/two-factor").await;
    assert_eq!(status.body["data"]["enabled"], true);
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_codes_during_the_setup_are_limited_and_a_new_secret_does_not_reset_them(
    pool: PgPool,
) {
    shared_kernel::migrate(&pool).await.unwrap();
    insert_user(&pool, EMAIL, "62900000001").await;
    let mut browser = Browser::new(&pool);
    browser.sign_in(EMAIL, PASSWORD).await;
    start(&mut browser).await;
    for _ in 0..5 {
        let wrong = post(
            &mut browser,
            "/two-factor/confirm",
            json!({ "code": "abc" }),
        )
        .await;
        assert_eq!(wrong.status, 422);
    }

    let secret = start(&mut browser).await;
    let code = AwsLcTotp::code(&secret, clock::now().unix_timestamp() / 30);
    let limited = post(&mut browser, "/two-factor/confirm", json!({ "code": code })).await;

    assert_eq!((limited.status, limited.retry_after), (429, true));
    let status = browser.get("/two-factor").await;
    assert_eq!(status.body["data"]["enabled"], false);
}

async fn notice_kinds(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT kind FROM auth.notices ORDER BY occurred_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn turning_it_on_and_off_and_a_block_each_leave_one_notice(pool: PgPool) {
    let mut enabled = enable(&pool).await;
    assert_eq!(notice_kinds(&pool).await, ["two_factor_enabled"]);
    let mut browser = at_second_step(&pool).await;
    for _ in 0..7 {
        verify(&mut browser, "abc").await;
    }
    let expected = ["two_factor_enabled", "second_step_blocked"];
    assert_eq!(notice_kinds(&pool).await, expected);

    sqlx::query("DELETE FROM auth.rate_limits WHERE scope = 'wrong_second_factors_per_user'")
        .execute(&pool)
        .await
        .unwrap();
    for _ in 0..5 {
        assert_eq!(verify(&mut browser, "abc").await.status, 422);
    }
    assert_eq!(notice_kinds(&pool).await, expected);

    sqlx::query("DELETE FROM auth.rate_limits")
        .execute(&pool)
        .await
        .unwrap();
    let body = json!({ "current_password": PASSWORD, "code": enabled.next_code() });
    let disabled = post(&mut enabled.browser, "/two-factor/disable", body).await;
    assert_eq!(disabled.status, 200);
    assert_eq!(notice_kinds(&pool).await[2..], ["two_factor_disabled"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_client_that_disconnects_cannot_suppress_the_block_notice(pool: PgPool) {
    enable(&pool).await;
    let mut browser = at_second_step(&pool).await;
    for _ in 0..4 {
        verify(&mut browser, "abc").await;
    }
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE auth.notices IN EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let request = tokio::spawn(async move { verify(&mut browser, "abc").await.status });
    let mut is_waiting = false;
    for _ in 0..500 {
        is_waiting = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if is_waiting {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(is_waiting);
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    lock.rollback().await.unwrap();

    for _ in 0..200 {
        if notice_kinds(&pool).await.len() == 2 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the notice was not saved");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_opened_invitation_survives_the_second_step(pool: PgPool) {
    let enabled = enable(&pool).await;
    let mut browser = Browser::new(&pool);
    let invitation = ("__Host-invitation".to_string(), "opened".to_string());
    browser.cookies.push(invitation);

    browser.sign_in(EMAIL, PASSWORD).await;
    let verified = verify(&mut browser, &enabled.next_code()).await;

    assert_eq!(verified.status, 200);
    assert_eq!(browser.cookie("invitation"), Some("opened"));
}
