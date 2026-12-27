use std::net::SocketAddr;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, request};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use time::Duration;
use tokio::task::JoinSet;
use tower::ServiceExt;

use super::*;
use crate::enterprise::value_objects::Role;
use crate::infra::http::{protect, router as auth_router};
use crate::test_support::{
    context, insert_agency, insert_member, insert_unverified_user, insert_user, insert_workspace,
    person_events, secrets, showing_the_active_account,
};

mod active_account;

const PASSWORD: &str = "senhalonga1!";
const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

#[derive(Clone)]
pub struct Browser {
    pub router: Router,
    pub cookies: Vec<(String, String)>,
    pub ip: [u8; 4],
}

pub struct Reply {
    pub status: u16,
    pub body: Value,
    pub bytes: Vec<u8>,
    pub set_cookies: Vec<String>,
    pub retry_after: bool,
}

impl Browser {
    pub fn new(pool: &PgPool) -> Self {
        let context = context(pool.clone());
        let business = Router::new().route(
            "/business",
            get(async |actor: Actor| actor.require("audit:read").map(|()| "ok")),
        );
        Self {
            router: showing_the_active_account(protect(
                auth_router(context.clone()).merge(business),
                &context,
            )),
            cookies: Vec::new(),
            ip: [192, 0, 2, 1],
        }
    }

    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|(key, _)| key.strip_prefix("__Host-") == Some(name))
            .map(|(_, value)| value.as_str())
    }

    fn has_no_session_cookie(&self) -> bool {
        ["access", "refresh"].map(|name| self.cookie(name)) == [None, None]
    }

    pub async fn send(&mut self, request: request::Builder, body: Option<Value>) -> Reply {
        let cookies: Vec<String> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let mut request = request
            .header(header::USER_AGENT, CHROME)
            .header(header::COOKIE, cookies.join("; "));
        if body.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let mut request = request
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from((self.ip, 4000))));
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let retry_after = response.headers().contains_key(header::RETRY_AFTER);
        let set_cookies: Vec<String> = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|value| value.to_str().unwrap().to_string())
            .collect();
        for cookie in &set_cookies {
            let (name, value) = cookie.split(';').next().unwrap().split_once('=').unwrap();
            self.cookies.retain(|(key, _)| key != name);
            if !value.is_empty() {
                self.cookies.push((name.to_string(), value.to_string()));
            }
        }
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            bytes: bytes.to_vec(),
            set_cookies,
            retry_after,
        }
    }

    pub async fn get(&mut self, uri: &str) -> Reply {
        self.send(Request::get(uri), None).await
    }

    pub async fn write(&mut self, method: &str, uri: &str, body: Option<Value>) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("sec-fetch-site", "same-origin");
        self.send(request, body).await
    }

    pub async fn sign_in(&mut self, email: &str, password: &str) -> Reply {
        let body = json!({ "email": email, "password": password });
        self.write("POST", "/sign-in", Some(body)).await
    }

    async fn refresh(&mut self) -> Reply {
        self.write("POST", "/sessions/refresh", None).await
    }
}

async fn signed_in(pool: &PgPool, email: &str) -> Browser {
    let mut browser = Browser::new(pool);
    assert_eq!(browser.sign_in(email, PASSWORD).await.status, 200);
    browser
}

async fn database(pool: &PgPool) -> Uuid {
    shared_kernel::migrate(pool).await.unwrap();
    insert_user(pool, "ana@example.com", "62900000001").await
}

async fn execute(pool: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_catalogue_shows_only_in_an_individual_account_of_the_list(pool: PgPool) {
    let ana = database(&pool).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let caio = insert_user(&pool, "caio@example.com", "62900000003").await;
    let listed = insert_workspace(&pool, "52998224725").await;
    let other = insert_workspace(&pool, "11144477735").await;
    let agency = insert_agency(&pool, "11222333000181").await;
    insert_member(&pool, listed, ana, Role::Owner).await;
    insert_member(&pool, other, bia, Role::Owner).await;
    insert_member(&pool, agency, caio, Role::Owner).await;
    let shown = async |properties: bool, accounts: &[Uuid], email: &str| {
        let mut context = context(pool.clone());
        context.config.properties_enabled = properties;
        context.config.agency_properties_enabled = properties;
        let context = context.with_catalogue_accounts(accounts.to_vec());
        let mut browser = Browser::new(&pool);
        browser.router = protect(auth_router(context.clone()), &context);
        assert_eq!(browser.sign_in(email, PASSWORD).await.status, 200);
        let me = browser.get("/me").await.body;
        // The site has a list of its own.
        assert_eq!(me["data"].get("site_enabled"), None);
        me["data"].get("catalogue_enabled").cloned()
    };
    let list = [listed, agency];
    for (properties, accounts, email, expected) in [
        (true, &list[..], "ana@example.com", Some(json!(true))),
        (true, &list[..], "bia@example.com", None),
        (true, &list[..], "caio@example.com", None),
        (false, &list[..], "ana@example.com", None),
        (true, &list[..0], "ana@example.com", None),
    ] {
        let found = shown(properties, accounts, email).await;
        assert_eq!(found, expected, "{email} {properties}");
    }
    execute(&pool, "UPDATE auth.workspaces SET suspended_at = now()").await;
    assert_eq!(shown(true, &list, "ana@example.com").await, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn sign_in_sets_only_protected_cookies_and_no_token_in_the_body(pool: PgPool) {
    let ana = database(&pool).await;
    let mut browser = Browser::new(&pool);

    let reply = browser.sign_in(" Ana@Example.com", PASSWORD).await;

    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, json!({ "data": { "status": "signed_in" } }));
    assert_eq!(reply.set_cookies.len(), 3);
    for (cookie, max_age) in reply.set_cookies.iter().zip(["900", "2592000", "15552000"]) {
        assert!(cookie.starts_with("__Host-"), "{cookie}");
        assert!(
            cookie.ends_with(&format!(
                "; Path=/; Max-Age={max_age}; HttpOnly; Secure; SameSite=Lax"
            )),
            "{cookie}"
        );
    }
    let me = browser.get("/me").await;
    assert_eq!(
        me.body,
        json!({ "data": {
            "id": ana,
            "name": "Pessoa Inventada",
            "email": "ana@example.com",
            "phone": "+5562900000001",
            "agency_creation_enabled": false,
            "departures_enabled": false,
            "properties_enabled": false,
            "developments_enabled": false,
            "development_units_enabled": false,
            "rental_months_enabled": false,
            "rental_fees_enabled": false,
            "can_register_properties": false,
            "contract_templates_enabled": false,
            "workspace": null,
        } })
    );
    let refresh = browser.cookie("refresh").unwrap();
    let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM auth.refresh_tokens")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_ne!(stored[0], refresh);
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_password_unknown_unverified_and_too_long_return_the_same_401(pool: PgPool) {
    database(&pool).await;
    insert_unverified_user(&pool, "bia@example.com", "62900000002").await;
    let mut browser = Browser::new(&pool);
    let too_long = "é".repeat(129);

    let mut replies = Vec::new();
    for (email, password) in [
        ("ana@example.com", "outrasenha1!"),
        ("ninguem@example.com", PASSWORD),
        ("bia@example.com", PASSWORD),
        ("ana@example.com", too_long.as_str()),
        ("ana@example.com", ""),
    ] {
        let reply = browser.sign_in(email, password).await;
        assert!(reply.set_cookies.is_empty(), "{email}");
        replies.push((reply.status, reply.body));
    }

    assert_eq!(replies[0].0, 401);
    assert!(replies.iter().all(|reply| *reply == replies[0]));
    let invalid = browser.sign_in("ana", PASSWORD).await;
    assert_eq!(invalid.status, 422);
    assert_eq!(invalid.body["error"]["field"], "email");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_phone_still_to_verify_gets_the_sign_up_cookie_and_no_session(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let id = insert_unverified_user(&pool, "bia@example.com", "62900000002").await;
    execute(&pool, "UPDATE auth.users SET email_verified_at = now()").await;
    let mut browser = Browser::new(&pool);

    let reply = browser.sign_in("bia@example.com", PASSWORD).await;

    assert_eq!(reply.status, 200);
    assert_eq!(reply.body["data"]["status"], "verification_required");
    assert_eq!(reply.set_cookies.len(), 2);
    let token = browser.cookie("sign_up").unwrap();
    let user = pending_flow::SIGN_UP.read(secrets().as_ref(), token, clock::now());
    assert_eq!(user.unwrap(), id);
    assert_eq!(browser.get("/me").await.status, 401);
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn twenty_parallel_failures_never_pass_the_limit_for_known_or_unknown_emails(pool: PgPool) {
    database(&pool).await;
    for email in ["ana@example.com", "ninguem@example.com"] {
        let mut attempts = JoinSet::new();
        for _ in 0..20 {
            let mut browser = Browser::new(&pool);
            attempts.spawn(async move { browser.sign_in(email, "errada1!errada").await });
        }
        let replies = attempts.join_all().await;
        let count = |status| {
            replies
                .iter()
                .filter(|reply| reply.status == status)
                .count()
        };

        assert_eq!((count(401), count(429)), (5, 15), "{email}");
        assert!(replies.iter().all(|r| r.retry_after == (r.status == 429)));
    }
    let mut browser = Browser::new(&pool);
    assert_eq!(
        browser.sign_in("ana@example.com", PASSWORD).await.status,
        429
    );
    browser.ip = [192, 0, 2, 2];
    assert_eq!(
        browser.sign_in("ana@example.com", PASSWORD).await.status,
        200
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn successful_sign_ins_do_not_count_and_too_long_passwords_do(pool: PgPool) {
    database(&pool).await;
    let mut browser = Browser::new(&pool);
    for _ in 0..6 {
        assert_eq!(
            browser.sign_in("ana@example.com", PASSWORD).await.status,
            200
        );
    }
    let too_long = "a".repeat(129);
    for _ in 0..5 {
        assert_eq!(
            browser.sign_in("ana@example.com", &too_long).await.status,
            401
        );
    }
    assert_eq!(
        browser.sign_in("ana@example.com", PASSWORD).await.status,
        429
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn reusing_a_replaced_refresh_token_ends_the_whole_family(pool: PgPool) {
    database(&pool).await;
    let mut victim = signed_in(&pool, "ana@example.com").await;
    let mut thief = victim.clone();
    let mut other_device = signed_in(&pool, "ana@example.com").await;
    assert_eq!(victim.refresh().await.status, 204);
    assert_ne!(victim.cookie("refresh"), thief.cookie("refresh"));
    execute(
        &pool,
        "UPDATE auth.refresh_tokens SET replaced_at = replaced_at - interval '10 seconds'",
    )
    .await;

    let stolen = thief.refresh().await;

    assert_eq!(stolen.status, 401);
    assert!(stolen.set_cookies.iter().all(|c| c.contains("Max-Age=0")));
    assert_eq!(victim.get("/me").await.status, 401);
    assert_eq!(victim.refresh().await.status, 401);
    assert_eq!(other_device.get("/me").await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn tabs_refreshing_at_the_same_time_stay_signed_in(pool: PgPool) {
    database(&pool).await;
    let browser = signed_in(&pool, "ana@example.com").await;
    let mut tabs = JoinSet::new();
    for _ in 0..8 {
        let mut tab = browser.clone();
        tabs.spawn(async move {
            let reply = tab.refresh().await;
            (reply.status, reply.set_cookies.len(), tab)
        });
    }
    let replies = tabs.join_all().await;

    assert!(replies.iter().all(|(status, _, _)| *status == 204));
    let rotated: Vec<_> = replies.iter().filter(|(_, count, _)| *count == 2).collect();
    assert_eq!(rotated.len(), 1);
    let mut winner = rotated[0].2.clone();
    assert_eq!(winner.refresh().await.status, 204);
    assert_eq!(winner.get("/me").await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn missing_or_unknown_refresh_tokens_return_401(pool: PgPool) {
    database(&pool).await;
    let mut browser = Browser::new(&pool);
    assert_eq!(browser.refresh().await.status, 401);
    browser.cookies = vec![("__Host-refresh".into(), "desconhecido".into())];
    assert_eq!(browser.refresh().await.status, 401);
    assert!(browser.has_no_session_cookie());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_session_ends_after_30_days_without_use_and_each_refresh_renews_it(pool: PgPool) {
    database(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    execute(
        &pool,
        "UPDATE auth.sessions SET last_used_at = now() - interval '29 days 23 hours'",
    )
    .await;
    assert_eq!(browser.refresh().await.status, 204);
    let last_used_at: OffsetDateTime = sqlx::query_scalar("SELECT last_used_at FROM auth.sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(clock::now() - last_used_at < Duration::MINUTE);

    execute(
        &pool,
        "UPDATE auth.sessions SET last_used_at = last_used_at - interval '30 days'",
    )
    .await;
    assert_eq!(browser.get("/me").await.status, 401);
    assert_eq!(browser.refresh().await.status, 401);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_session_in_daily_use_still_ends_90_days_after_the_sign_in(pool: PgPool) {
    database(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let age = async |interval: &str| {
        sqlx::query("UPDATE auth.sessions SET created_at = now() - $1::interval")
            .bind(interval)
            .execute(&pool)
            .await
            .unwrap();
    };
    age("89 days 23 hours").await;
    assert_eq!(browser.refresh().await.status, 204);
    assert_eq!(browser.get("/me").await.status, 200);

    age("90 days 1 minute").await;
    let mut other = signed_in(&pool, "ana@example.com").await;
    assert_eq!(browser.get("/me").await.status, 401);
    assert_eq!(browser.refresh().await.status, 401);
    let listed = other.get("/sessions").await;
    assert_eq!(listed.body["meta"]["total"], 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn writes_without_csrf_protection_return_403_and_change_nothing(pool: PgPool) {
    database(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let session_id = browser.get("/sessions").await.body["data"][0]["id"].clone();
    let one = format!("/sessions/{}", session_id.as_str().unwrap());
    let credentials = json!({ "email": "ana@example.com", "password": PASSWORD });
    let refresh = browser.cookie("refresh").unwrap().to_string();

    for (method, uri, body) in [
        ("POST", "/sign-in", Some(credentials)),
        ("POST", "/sessions/refresh", None),
        ("POST", "/sign-out", None),
        ("DELETE", "/sessions", None),
        ("DELETE", one.as_str(), None),
    ] {
        for site in [None, Some("cross-site"), Some("same-site")] {
            let mut request = Request::builder().method(method).uri(uri);
            if let Some(site) = site {
                request = request.header("sec-fetch-site", site);
            }
            let reply = browser.send(request, body.clone()).await;
            assert_eq!(reply.status, 403, "{method} {uri} {site:?}");
            assert!(reply.set_cookies.is_empty());
        }
    }

    assert_eq!(browser.get("/sessions").await.body["meta"]["total"], 1);
    assert_eq!(browser.cookie("refresh"), Some(refresh.as_str()));
    let replaced: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth.refresh_tokens WHERE replaced_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(replaced, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn lists_the_own_sessions_with_the_current_one_first(pool: PgPool) {
    database(&pool).await;
    let mut first = signed_in(&pool, "ana@example.com").await;
    let mut second = signed_in(&pool, "ana@example.com").await;
    signed_in(&pool, "ana@example.com").await;

    let reply = first.get("/sessions").await;

    assert_eq!(
        reply.body["meta"],
        json!({ "page": 1, "per_page": 20, "total": 3 })
    );
    let sessions = reply.body["data"].as_array().unwrap();
    assert_eq!(sessions[0]["current"], true);
    assert_eq!(sessions[0]["device"], "Chrome no Windows");
    assert_eq!(sessions[0]["mobile"], false);
    assert_eq!(sessions[1]["current"], false);
    assert!(sessions[1]["last_used_at"].as_str() > sessions[2]["last_used_at"].as_str());
    let page = second.get("/sessions?per_page=1&page=2").await;
    assert_eq!(page.body["data"].as_array().unwrap().len(), 1);
    assert_eq!(page.body["data"][0]["current"], false);
    assert_eq!(second.get("/sessions?per_page=101").await.status, 422);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_ended_session_stops_on_the_next_request(pool: PgPool) {
    database(&pool).await;
    let mut phone = signed_in(&pool, "ana@example.com").await;
    let mut laptop = signed_in(&pool, "ana@example.com").await;
    let phone_id = phone.get("/sessions").await.body["data"][0]["id"].clone();
    let uri = format!("/sessions/{}", phone_id.as_str().unwrap());

    let ended = laptop.write("DELETE", &uri, None).await;

    assert_eq!(ended.status, 200);
    assert_eq!(ended.body["data"]["id"], phone_id);
    assert!(ended.set_cookies.is_empty());
    assert_eq!(phone.get("/me").await.status, 401);
    assert_eq!(phone.refresh().await.status, 401);
    assert_eq!(laptop.write("DELETE", &uri, None).await.status, 404);
    assert_eq!(laptop.get("/me").await.status, 200);

    let laptop_id = laptop.get("/sessions").await.body["data"][0]["id"].clone();
    let uri = format!("/sessions/{}", laptop_id.as_str().unwrap());
    assert_eq!(laptop.write("DELETE", &uri, None).await.status, 200);
    assert!(laptop.has_no_session_cookie());
}

#[sqlx::test(migrations = "./migrations")]
async fn ending_all_includes_the_current_one_and_spares_other_users(pool: PgPool) {
    database(&pool).await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    let mut bia = signed_in(&pool, "bia@example.com").await;
    let mut phone = signed_in(&pool, "ana@example.com").await;
    let mut laptop = signed_in(&pool, "ana@example.com").await;
    let mut kept_cookies = laptop.clone();

    assert_eq!(laptop.write("DELETE", "/sessions", None).await.status, 204);

    assert!(laptop.has_no_session_cookie());
    assert_eq!(kept_cookies.get("/me").await.status, 401);
    assert_eq!(kept_cookies.refresh().await.status, 401);
    assert_eq!(phone.get("/me").await.status, 401);
    assert_eq!(bia.get("/me").await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn signing_out_ends_the_current_session_only(pool: PgPool) {
    database(&pool).await;
    let mut phone = signed_in(&pool, "ana@example.com").await;
    let mut laptop = signed_in(&pool, "ana@example.com").await;
    let mut copied = laptop.clone();

    assert_eq!(laptop.write("POST", "/sign-out", None).await.status, 204);

    assert!(laptop.has_no_session_cookie());
    assert_eq!(copied.get("/me").await.status, 401);
    assert_eq!(copied.write("POST", "/sign-out", None).await.status, 204);
    assert_eq!(phone.get("/me").await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn nobody_sees_or_ends_the_session_of_another_user_of_the_same_workspace(pool: PgPool) {
    let ana = database(&pool).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let workspace = insert_workspace(&pool, "52998224725").await;
    insert_member(&pool, workspace, ana, Role::Owner).await;
    insert_member(&pool, workspace, bia, Role::Assistant).await;
    let mut owner = signed_in(&pool, "ana@example.com").await;
    let mut assistant = signed_in(&pool, "bia@example.com").await;
    let id = assistant.get("/sessions").await.body["data"][0]["id"].clone();

    let refused = owner
        .write(
            "DELETE",
            &format!("/sessions/{}", id.as_str().unwrap()),
            None,
        )
        .await;

    assert_eq!(refused.status, 404);
    assert_eq!(person_events(&pool, bia).await, ["session_started"]);
    let listed = owner.get("/sessions").await.body;
    assert_eq!(listed["meta"]["total"], 1);
    assert_ne!(listed["data"][0]["id"], id);
    assert_eq!(assistant.get("/me").await.status, 200);
    assert_eq!(
        owner.write("DELETE", "/sessions/nope", None).await.status,
        404
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_actor_follows_the_current_membership_on_every_request(pool: PgPool) {
    let ana = database(&pool).await;
    let mut browser = Browser::new(&pool);
    assert_eq!(browser.get("/business").await.status, 401);
    browser.sign_in("ana@example.com", PASSWORD).await;
    let without_workspace = browser.get("/business").await;
    assert_eq!(without_workspace.status, 403);
    assert_eq!(
        without_workspace.body["error"]["code"],
        "workspace_required"
    );

    let workspace = insert_workspace(&pool, "52998224725").await;
    insert_member(&pool, workspace, ana, Role::Admin).await;
    assert_eq!(browser.get("/business").await.status, 200);
    let me = browser.get("/me").await.body;
    assert_eq!(me["data"]["workspace"]["id"], json!(workspace));
    assert_eq!(me["data"]["workspace"]["role"], "admin");
    assert!(
        me["data"]["workspace"]["permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("audit:read"))
    );

    execute(&pool, "UPDATE auth.members SET role = 'assistant'").await;
    let demoted = browser.get("/business").await;
    assert_eq!(demoted.body["error"]["code"], "forbidden");

    execute(&pool, "UPDATE auth.members SET deleted_at = now()").await;
    let removed = browser.get("/business").await;
    assert_eq!(removed.body["error"]["code"], "workspace_required");

    execute(&pool, "UPDATE auth.users SET deleted_at = now()").await;
    assert_eq!(browser.get("/business").await.status, 401);
}

#[sqlx::test(migrations = "./migrations")]
async fn session_changes_enter_the_record_of_the_person_and_no_account(pool: PgPool) {
    let ana = database(&pool).await;
    signed_in(&pool, "ana@example.com").await;
    let workspace = insert_workspace(&pool, "52998224725").await;
    insert_member(&pool, workspace, ana, Role::Owner).await;

    let mut browser = signed_in(&pool, "ana@example.com").await;
    browser.write("POST", "/sign-out", None).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let mut thief = browser.clone();
    browser.refresh().await;
    execute(
        &pool,
        "UPDATE auth.refresh_tokens SET replaced_at = replaced_at - interval '10 seconds'",
    )
    .await;
    thief.refresh().await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    browser.write("DELETE", "/sessions", None).await;

    assert_eq!(
        person_events(&pool, ana).await,
        [
            "session_started",
            "session_started",
            "session_ended",
            "session_started",
            "session_ended_token_reused",
            "session_started",
            "all_sessions_ended",
        ]
    );
    let published: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(published, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn failures_from_many_addresses_stop_at_20_per_email_in_any_spelling(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    insert_user(&pool, "anasilva@gmail.com", "62900000001").await;
    let mut browser = Browser::new(&pool);
    for (known, unknown) in [
        ("anasilva@gmail.com", "ninguem@gmail.com"),
        ("Ana.Silva+x@gmail.com", "nin.guem+x@gmail.com"),
    ] {
        for host in 0..10 {
            browser.ip = [198, 51, 100, host];
            for email in [known, unknown] {
                assert_eq!(browser.sign_in(email, "errada1!errada").await.status, 401);
            }
        }
    }
    browser.ip = [203, 0, 113, 1];
    for email in ["anasilva@gmail.com", "ninguem@gmail.com"] {
        let refused = browser.sign_in(email, PASSWORD).await;
        assert_eq!(refused.status, 429, "{email}");
        assert!(refused.retry_after);
    }
}

/// 20 failures of others in one hour, the most that an e-mail takes, from 10 addresses.
pub async fn others_fail(pool: &PgPool, email: &str) {
    let mut others = Browser::new(pool);
    for attempt in 0..20 {
        others.ip = [198, 51, 100, attempt % 10];
        assert_eq!(others.sign_in(email, "errada1!errada").await.status, 401);
    }
    others.ip = [203, 0, 113, 1];
    assert_eq!(others.sign_in(email, PASSWORD).await.status, 429);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_failures_of_others_do_not_keep_out_a_browser_that_signed_in_before(pool: PgPool) {
    database(&pool).await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    let mut known = signed_in(&pool, "ana@example.com").await;
    let mut of_bia = signed_in(&pool, "bia@example.com").await;
    assert_eq!(known.write("POST", "/sign-out", None).await.status, 204);

    others_fail(&pool, "ana@example.com").await;

    known.ip = [203, 0, 113, 2];
    of_bia.ip = [203, 0, 113, 3];
    let ana = known.sign_in("ana@example.com", PASSWORD).await;
    assert_eq!(ana.status, 200);
    let other_person = of_bia.sign_in("ana@example.com", PASSWORD).await;
    assert_eq!(other_person.status, 429);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_known_browser_has_the_same_limits_by_itself(pool: PgPool) {
    database(&pool).await;
    let mut known = signed_in(&pool, "ana@example.com").await;
    let mut another = signed_in(&pool, "ana@example.com").await;
    for host in 1..=4 {
        known.ip = [198, 51, 100, host];
        for _ in 0..5 {
            let wrong = known.sign_in("ana@example.com", "errada1!errada").await;
            assert_eq!(wrong.status, 401);
        }
        let sixth = known.sign_in("ana@example.com", PASSWORD).await;
        assert_eq!(sixth.status, 429, "per e-mail and address");
    }

    known.ip = [203, 0, 113, 1];
    let refused = known.sign_in("ana@example.com", PASSWORD).await;
    assert_eq!(refused.status, 429, "per e-mail");
    another.ip = [203, 0, 113, 2];
    let accepted = another.sign_in("ana@example.com", PASSWORD).await;
    assert_eq!(accepted.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_password_leaves_only_the_browser_that_changed_it_known(pool: PgPool) {
    database(&pool).await;
    let mut old = Vec::new();
    for _ in 0..3 {
        old.push(signed_in(&pool, "ana@example.com").await);
    }
    let mut owner = signed_in(&pool, "ana@example.com").await;
    let new = "outrasenha2?";
    let body = json!({ "current_password": PASSWORD, "password": new });
    let changed = owner.write("PUT", "/password", Some(body)).await;
    assert_eq!(changed.status, 204);

    let mut tried = 0;
    for (number, browser) in (0..).zip(&mut old) {
        for attempt in 0..20 {
            browser.ip = [10, number, 0, attempt / 5];
            let reply = browser.sign_in("ana@example.com", "errada1!errada").await;
            tried += u32::from(reply.status == 401);
        }
    }

    assert_eq!(tried, 20, "one count for all of them");
    old[0].ip = [203, 0, 113, 1];
    let previous = old[0].sign_in("ana@example.com", new).await;
    assert_eq!(previous.status, 429);
    owner.ip = [203, 0, 113, 2];
    let current = owner.sign_in("ana@example.com", new).await;
    assert_eq!(current.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_failures_of_others_do_not_stop_the_forms_of_who_is_signed_in(pool: PgPool) {
    database(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    others_fail(&pool, "ana@example.com").await;
    let mut change = async |current: &str, host: u8| {
        browser.ip = [203, 0, 113, host];
        let body = json!({ "current_password": current, "password": "outrasenha2?" });
        browser.write("PUT", "/password", Some(body)).await.status
    };

    for attempt in 0..20 {
        assert_eq!(change("errada1!errada", 10 + attempt % 10).await, 422);
    }
    assert_eq!(change(PASSWORD, 30).await, 429);
    execute(&pool, "DELETE FROM auth.rate_limits").await;
    others_fail(&pool, "ana@example.com").await;
    assert_eq!(change(PASSWORD, 30).await, 204);
}

#[sqlx::test(migrations = "./migrations")]
async fn failures_with_many_emails_stop_at_30_per_ip(pool: PgPool) {
    database(&pool).await;
    let mut browser = Browser::new(&pool);
    for number in 0..30 {
        let email = format!("pessoa{number}@example.com");
        assert_eq!(browser.sign_in(&email, PASSWORD).await.status, 401);
    }
    assert_eq!(
        browser.sign_in("ana@example.com", PASSWORD).await.status,
        429
    );
    browser.ip = [192, 0, 2, 2];
    assert_eq!(
        browser.sign_in("ana@example.com", PASSWORD).await.status,
        200
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_expired_or_foreign_access_token_of_a_live_session_returns_401(pool: PgPool) {
    let user_id = database(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let session_id = browser.get("/sessions").await.body["data"][0]["id"].clone();
    let user = SignedInUser {
        user_id,
        session_id: serde_json::from_value(session_id).unwrap(),
    };
    let keys = context(pool.clone()).config.access_token_keys;
    let foreign = AccessTokenKeys::from_hex(&"04".repeat(32), None).unwrap();
    let now = clock::now();
    for (token, status) in [
        (keys.issue(user, now).unwrap(), 200),
        (keys.issue(user, now - Duration::minutes(15)).unwrap(), 401),
        (foreign.issue(user, now).unwrap(), 401),
    ] {
        browser.cookies = vec![("__Host-access".into(), token)];
        assert_eq!(browser.get("/me").await.status, status);
        assert_eq!(browser.get("/business").await.status == 401, status == 401);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn signing_out_works_after_the_access_token_expired(pool: PgPool) {
    database(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let mut copied = browser.clone();
    browser.cookies.retain(|(name, _)| name != "__Host-access");

    assert_eq!(browser.write("POST", "/sign-out", None).await.status, 204);

    assert!(browser.has_no_session_cookie());
    assert_eq!(copied.get("/me").await.status, 401);
    assert_eq!(copied.refresh().await.status, 401);
    let again = browser.write("POST", "/sign-out", None).await;
    assert_eq!((again.status, again.set_cookies.len()), (204, 2));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deleted_user_cannot_refresh(pool: PgPool) {
    database(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    execute(&pool, "UPDATE auth.users SET deleted_at = now()").await;

    assert_eq!(browser.refresh().await.status, 401);
    assert!(browser.has_no_session_cookie());
}

#[sqlx::test(migrations = "./migrations")]
async fn only_the_provider_webhook_accepts_writes_without_csrf_protection(pool: PgPool) {
    let api = Router::new()
        .route("/webhooks/evolution", post(async || "received"))
        .route("/webhooks/other", post(async || "received"));
    let router = Router::new().nest("/api", protect(api, &context(pool)));

    for (uri, status) in [
        ("/api/webhooks/evolution", 200),
        ("/api/webhooks/other", 403),
    ] {
        let request = Request::post(uri).body(Body::empty()).unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status().as_u16(), status, "{uri}");
    }
}
