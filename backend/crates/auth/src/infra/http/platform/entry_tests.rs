use axum::routing::get;
use serde_json::{Value, json};
use shared_kernel::clock;
use sqlx::PgPool;
use tokio::task::JoinSet;
use uuid::Uuid;

use super::*;
use crate::infra::crypto::AwsLcTotp;
use crate::infra::gateways::stub::captured_logs;
use crate::infra::http::client_ip::resolve_client_ip;
use crate::infra::http::session::tests::{Browser, Reply};
use crate::test_support::{context, insert_user, person_events, wait_for_a_blocked_query};

const EMAIL: &str = "ana@example.com";
const PASSWORD: &str = "senhalonga1!";
const NOT_ENTERED: (u16, Option<&str>) = (403, Some("platform_entry_required"));
const NO_TWO_STEPS: (u16, Option<&str>) = (403, Some("two_factor_required"));
const UNKNOWN: (u16, Option<&str>) = (404, Some("not_found"));
const INSIDE: (u16, Option<&str>) = (200, None);

/// The sign-in, the area with its real access, and one more route behind the entry.
fn browser(pool: &PgPool) -> Browser {
    let context = context(pool.clone());
    let entered = middleware::from_fn_with_state(context.platform_access.clone(), only_who_entered);
    let probe = Router::new()
        .route("/probe", only(get(async || "seen")))
        .route_layer(entered);
    let area = for_the_team(platform_router(&context).merge(probe), &context);
    let mut browser = Browser::new(pool);
    browser.router = browser
        .router
        .nest("/platform", area)
        .fallback(no_route)
        .layer(middleware::from_fn_with_state(context, resolve_client_ip));
    browser
}

struct Person {
    id: Uuid,
    browser: Browser,
    secret: String,
    step: i64,
    recovery_codes: Vec<String>,
}

impl Person {
    /// Signed in with the two steps on, and without an account.
    async fn new(pool: &PgPool) -> Self {
        shared_kernel::migrate(pool).await.unwrap();
        let id = insert_user(pool, EMAIL, "62900000001").await;
        let mut browser = browser(pool);
        assert_eq!(browser.sign_in(EMAIL, PASSWORD).await.status, 200);
        let body = json!({ "current_password": PASSWORD });
        let started = post(&mut browser, "/two-factor", body).await;
        let secret = started.body["data"]["secret"].as_str().unwrap().to_string();
        let step = clock::now().unix_timestamp() / 30;
        let body = json!({ "code": AwsLcTotp::code(&secret, step) });
        let on = post(&mut browser, "/two-factor/confirm", body).await;
        assert_eq!(on.status, 200, "{}", on.body);
        let recovery_codes = on.body["data"]["recovery_codes"].clone();
        Self {
            id,
            browser,
            secret,
            step,
            recovery_codes: serde_json::from_value(recovery_codes).unwrap(),
        }
    }

    async fn of_the_team(pool: &PgPool) -> Self {
        let person = Self::new(pool).await;
        join_the_team(pool).await;
        person
    }

    fn app_code(&self) -> String {
        AwsLcTotp::code(&self.secret, self.step + 1)
    }

    fn recovery_code(&mut self) -> String {
        self.recovery_codes.pop().unwrap()
    }

    async fn another_session(&mut self, pool: &PgPool) -> Browser {
        let mut other = browser(pool);
        assert_eq!(other.sign_in(EMAIL, PASSWORD).await.status, 200);
        let body = json!({ "code": self.recovery_code() });
        let reply = post(&mut other, "/sign-in/second-step", body).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        other
    }
}

/// As `platform-team.sql` does, with the enrolment of now.
async fn join_the_team(pool: &PgPool) {
    run(
        pool,
        "INSERT INTO auth.platform_members SELECT gen_random_uuid(), user_id, id, now(), NULL FROM auth.two_factors",
    )
    .await;
}

async fn run(pool: &PgPool, sql: &'static str) {
    let changed = sqlx::query(sql).execute(pool).await.unwrap();
    assert_ne!(changed.rows_affected(), 0, "{sql}");
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

async fn entries(pool: &PgPool) -> i64 {
    count(pool, "SELECT count(*) FROM auth.platform_entries").await
}

async fn attempts(pool: &PgPool) -> Option<String> {
    let sql = "SELECT string_agg(r::text, ' ' ORDER BY r::text) FROM auth.rate_limits r";
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

async fn post(browser: &mut Browser, uri: &str, body: Value) -> Reply {
    browser.write("POST", uri, Some(body)).await
}

async fn enter(browser: &mut Browser, password: &str, code: &str) -> Reply {
    let body = json!({ "password": password, "code": code });
    post(browser, "/platform/entries", body).await
}

fn refusal(reply: &Reply) -> (u16, Option<&str>) {
    (reply.status, reply.body["error"]["code"].as_str())
}

async fn assert_door(browser: &mut Browser, expected: (u16, Option<&str>), when: &str) {
    let reply = browser.get("/platform/probe").await;
    assert_eq!(refusal(&reply), expected, "{when}");
}

#[sqlx::test(migrations = "./migrations")]
async fn password_and_code_open_the_area_for_4_hours_in_that_session_only(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let before = ana.browser.get("/platform/entry").await;
    let outside = json!({ "data": { "has_two_factor": true, "entered_until": null } });
    assert_eq!((before.status, before.body), (200, outside.clone()));
    assert_door(&mut ana.browser, NOT_ENTERED, "before").await;

    let code = ana.app_code();
    let entered = enter(&mut ana.browser, PASSWORD, &code).await;

    assert_eq!(entered.status, 200, "{}", entered.body);
    assert!(entered.body["data"]["entered_until"].is_string());
    assert_eq!(entered.body["data"]["has_two_factor"], true);
    assert_door(&mut ana.browser, INSIDE, "after").await;
    let read = ana.browser.get("/platform/entry").await;
    assert!(read.body["data"]["entered_until"].is_string());
    let lasts = "SELECT count(*) FROM auth.platform_entries e JOIN auth.sessions s ON s.id = e.session_id \
         AND s.user_id = e.user_id WHERE e.expires_at = e.entered_at + interval '4 hours'";
    assert_eq!(count(&pool, lasts).await, 1);

    let mut other = ana.another_session(&pool).await;
    assert_door(&mut other, NOT_ENTERED, "another session").await;
    assert_eq!(other.get("/platform/entry").await.body, outside);
}

/// Each change alone closes the door at the next request, and undone opens it again: nothing else closed it.
#[sqlx::test(migrations = "./migrations")]
async fn what_ends_in_the_middle_closes_the_area_at_the_next_request(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let code = ana.app_code();
    assert_eq!(enter(&mut ana.browser, PASSWORD, &code).await.status, 200);

    for (change, expected, undo) in [
        (
            "UPDATE auth.platform_entries SET expires_at = entered_at + interval '1 microsecond'",
            NOT_ENTERED,
            "UPDATE auth.platform_entries SET expires_at = entered_at + interval '4 hours'",
        ),
        (
            "UPDATE auth.sessions SET ended_at = now()",
            UNKNOWN,
            "UPDATE auth.sessions SET ended_at = NULL",
        ),
        (
            "UPDATE auth.platform_members SET removed_at = now()",
            UNKNOWN,
            "UPDATE auth.platform_members SET removed_at = NULL",
        ),
        (
            "UPDATE auth.users SET email_verified_at = NULL",
            UNKNOWN,
            "UPDATE auth.users SET email_verified_at = now()",
        ),
        (
            "UPDATE auth.users SET deleted_at = now()",
            UNKNOWN,
            "UPDATE auth.users SET deleted_at = NULL",
        ),
        (
            "UPDATE auth.users SET phone_verified_at = NULL",
            UNKNOWN,
            "UPDATE auth.users SET phone_verified_at = now()",
        ),
        (
            "UPDATE auth.two_factors SET enabled_at = NULL",
            NO_TWO_STEPS,
            "UPDATE auth.two_factors SET enabled_at = created_at",
        ),
        (
            "UPDATE auth.platform_members SET two_factor_id = gen_random_uuid()",
            NO_TWO_STEPS,
            "UPDATE auth.platform_members SET two_factor_id = (SELECT id FROM auth.two_factors)",
        ),
        // Set up again, with the row of the team already changed to it.
        (
            "UPDATE auth.two_factors SET enabled_at = now()",
            NOT_ENTERED,
            "UPDATE auth.two_factors SET enabled_at = created_at",
        ),
    ] {
        assert_door(&mut ana.browser, INSIDE, change).await;
        run(&pool, change).await;
        assert_door(&mut ana.browser, expected, change).await;
        if expected == NO_TWO_STEPS {
            let entry = ana.browser.get("/platform/entry").await;
            let closed = json!({ "data": { "has_two_factor": false, "entered_until": null } });
            assert_eq!(entry.body, closed, "{change}");
        }
        run(&pool, undo).await;
    }
    assert_door(&mut ana.browser, INSIDE, "all undone").await;
}

#[sqlx::test(migrations = "./migrations")]
async fn who_was_removed_and_put_back_enters_again(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let code = ana.recovery_code();
    assert_eq!(enter(&mut ana.browser, PASSWORD, &code).await.status, 200);
    run(&pool, "UPDATE auth.platform_members SET removed_at = now()").await;
    assert_door(&mut ana.browser, UNKNOWN, "removed").await;

    join_the_team(&pool).await;

    assert_door(&mut ana.browser, NOT_ENTERED, "put back").await;
    let code = ana.recovery_code();
    assert_eq!(enter(&mut ana.browser, PASSWORD, &code).await.status, 200);
    assert_door(&mut ana.browser, INSIDE, "entered again").await;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_password_ends_the_entries_from_before_it(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let mut other = ana.another_session(&pool).await;
    let codes = [ana.recovery_code(), ana.recovery_code()];
    for (browser, code) in [&mut ana.browser, &mut other].into_iter().zip(&codes) {
        assert_eq!(enter(browser, PASSWORD, code).await.status, 200);
        assert_door(browser, INSIDE, "before").await;
    }

    let body = json!({ "current_password": PASSWORD, "password": "outrasenha1!" });
    let changed = ana.browser.write("PUT", "/password", Some(body)).await;
    assert!(changed.status < 300, "{}", changed.body);

    assert_door(&mut ana.browser, NOT_ENTERED, "the session that goes on").await;
    assert_door(&mut other, UNKNOWN, "a session that ended").await;
    let code = ana.recovery_code();
    let entered = enter(&mut ana.browser, "outrasenha1!", &code).await;
    assert_eq!(entered.status, 200, "{}", entered.body);
    assert_door(&mut ana.browser, INSIDE, "with the new password").await;
}

/// The same answer as an unknown address to a right and to a wrong password: nothing is checked, counted or spent.
#[sqlx::test(migrations = "./migrations")]
async fn for_who_is_not_of_the_team_no_password_is_checked(pool: PgPool) {
    let mut ana = Person::new(&pool).await;
    let code = ana.app_code();
    let before = attempts(&pool).await;
    let mut signed_out = browser(&pool);
    for who in [&mut ana.browser, &mut signed_out] {
        for body in [
            json!({ "password": PASSWORD, "code": code }),
            json!({ "password": "errada1!errada", "code": "abc" }),
            json!({}),
            json!("not an entry"),
        ] {
            let unknown = post(who, "/nope", body.clone()).await;
            let answer = post(who, "/platform/entries", body).await;
            assert_eq!(refusal(&answer), UNKNOWN);
            assert_eq!(answer.bytes, unknown.bytes);
            assert_eq!(answer.set_cookies, unknown.set_cookies);
        }
    }
    assert_eq!(attempts(&pool).await, before);
    assert_eq!(entries(&pool).await, 0);

    join_the_team(&pool).await;
    assert_eq!(enter(&mut ana.browser, PASSWORD, &code).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn without_the_two_steps_of_the_team_no_password_is_checked(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let code = ana.recovery_code();
    for change in [
        "UPDATE auth.platform_members SET two_factor_id = gen_random_uuid()",
        "DELETE FROM auth.two_factors",
    ] {
        run(&pool, change).await;
        let before = attempts(&pool).await;
        for password in [PASSWORD, "errada1!errada"] {
            let reply = enter(&mut ana.browser, password, &code).await;
            assert_eq!(refusal(&reply), NO_TWO_STEPS, "{change}");
        }
        assert_eq!(attempts(&pool).await, before, "{change}");
    }
    assert_eq!(entries(&pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_attempts_are_counted_and_limited_as_in_the_sign_in(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let right = ana.recovery_code();
    run(&pool, "DELETE FROM auth.rate_limits").await;
    for (password, code, field, error) in [
        (
            "errada1!errada",
            right.as_str(),
            "password",
            "validation_error",
        ),
        (PASSWORD, "abc", "code", "code_invalid"),
    ] {
        for _ in 0..5 {
            let wrong = enter(&mut ana.browser, password, code).await;
            assert_eq!(refusal(&wrong), (422, Some(error)));
            assert_eq!(wrong.body["error"]["field"], field);
        }
        let limited = enter(&mut ana.browser, PASSWORD, &right).await;
        assert_eq!(
            (limited.status, limited.retry_after),
            (429, true),
            "{field}"
        );
        run(&pool, "DELETE FROM auth.rate_limits").await;
    }
    let told = "SELECT count(*) FROM auth.notices WHERE kind = 'second_step_blocked'";
    assert_eq!(count(&pool, told).await, 1);
    assert_eq!(entries(&pool).await, 0);

    // The right ones do not count.
    for _ in 0..6 {
        let code = ana.recovery_code();
        assert_eq!(enter(&mut ana.browser, PASSWORD, &code).await.status, 200);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn one_code_sent_at_once_opens_one_entry(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    for (code, total) in [(ana.app_code(), 1), (ana.recovery_code(), 2)] {
        let mut sent = JoinSet::new();
        for _ in 0..4 {
            let (mut browser, code) = (ana.browser.clone(), code.clone());
            sent.spawn(async move { enter(&mut browser, PASSWORD, &code).await.status });
        }
        let mut statuses = sent.join_all().await;
        statuses.sort_unstable();
        assert_eq!(statuses, [200, 422, 422, 422]);
        assert_eq!(entries(&pool).await, total);
        // The one that entered gave its attempt back, and the others count as wrong ones.
        let kept = "SELECT sum(cardinality(hits)) FROM auth.rate_limits WHERE scope = 'wrong_second_factors_per_user'";
        assert_eq!(count(&pool, kept).await, 3);
        run(&pool, "DELETE FROM auth.rate_limits").await;
    }
}

/// After the password and the code were checked, and before the entry is written.
#[sqlx::test(migrations = "./migrations")]
async fn what_changes_during_an_entry_refuses_it_and_does_not_spend_the_code(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let code = ana.recovery_code();
    for (change, expected, undo) in [
        (
            "UPDATE auth.users SET password_hash = 'fake:outrasenha1!'",
            (422, Some("validation_error")),
            "UPDATE auth.users SET password_hash = 'fake:senhalonga1!'",
        ),
        (
            "UPDATE auth.users SET deleted_at = now()",
            (422, Some("validation_error")),
            "UPDATE auth.users SET deleted_at = NULL",
        ),
        (
            "UPDATE auth.two_factors SET enabled_at = NULL",
            (422, Some("code_invalid")),
            "UPDATE auth.two_factors SET enabled_at = created_at",
        ),
        (
            "UPDATE auth.platform_members SET two_factor_id = gen_random_uuid()",
            NO_TWO_STEPS,
            "UPDATE auth.platform_members SET two_factor_id = (SELECT id FROM auth.two_factors)",
        ),
        (
            "UPDATE auth.platform_members SET removed_at = now()",
            NO_TWO_STEPS,
            "UPDATE auth.platform_members SET removed_at = NULL",
        ),
    ] {
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM auth.two_factors FOR UPDATE")
            .execute(&mut *held)
            .await
            .unwrap();
        // Nobody sees it until the end of the wait.
        sqlx::query(change).execute(&mut *held).await.unwrap();
        let meanwhile = async {
            wait_for_a_blocked_query(&pool).await;
            held.commit().await.unwrap();
        };
        let (reply, ()) = tokio::join!(enter(&mut ana.browser, PASSWORD, &code), meanwhile);
        assert_eq!(refusal(&reply), expected, "{change}");
        assert_eq!(entries(&pool).await, 0, "{change}");
        run(&pool, undo).await;
    }
    assert_eq!(enter(&mut ana.browser, PASSWORD, &code).await.status, 200);
}

/// The row of the entry is the record. A recovery code that was used is also in the record of the person.
#[sqlx::test(migrations = "./migrations")]
async fn an_entry_leaves_its_record_and_no_secret_in_the_log(pool: PgPool) {
    let mut ana = Person::of_the_team(&pool).await;
    let session_id: Uuid = sqlx::query_scalar("SELECT id FROM auth.sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    let right = ana.recovery_code();
    let tries = [
        ("errada1!errada", right.as_str(), 422),
        (PASSWORD, "codigo-errado", 422),
        (PASSWORD, right.as_str(), 200),
    ];
    let (statuses, logs) = captured_logs(async {
        let mut statuses = Vec::new();
        for (password, code, _) in tries {
            statuses.push(enter(&mut ana.browser, password, code).await.status);
        }
        statuses
    })
    .await;
    assert_eq!(statuses, tries.map(|(.., expected)| expected));

    let written = "INSERT INTO auth.platform_entries";
    assert!(logs.contains(written), "the log is on: {logs}");
    for secret in [
        PASSWORD,
        "errada1!errada",
        "codigo-errado",
        &right,
        &ana.secret,
        EMAIL,
        "192.0.2.1",
    ] {
        assert!(!logs.contains(secret), "{secret}: {logs}");
    }
    let recorded: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT user_id, session_id FROM auth.platform_entries")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(recorded, [(ana.id, session_id)]);
    let events = person_events(&pool, ana.id).await;
    let used = events.iter().filter(|event| *event == "recovery_code_used");
    assert_eq!(used.count(), 1, "{events:?}");
}
