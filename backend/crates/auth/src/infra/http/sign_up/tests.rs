use std::net::SocketAddr;

use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Actor, Channel};
use sqlx::PgPool;
use tokio::task::JoinSet;
use tower::ServiceExt;

use super::*;
use crate::application::gateways::{InMemoryEmailGateway, InMemoryWhatsAppGateway};
use crate::enterprise::value_objects::{Email, Password, RateLimit};
use crate::infra::http::{protect, router as auth_router};
use crate::test_support::{code_in, context, insert_user, person_events};

struct Api {
    router: Router,
    pool: PgPool,
    email: Arc<InMemoryEmailGateway>,
    whatsapp: Arc<InMemoryWhatsAppGateway>,
}

struct Reply {
    status: u16,
    body: Value,
    cookies: Vec<String>,
    has_retry_after: bool,
}

impl Api {
    fn new(pool: &PgPool) -> Self {
        Self::with(pool, |_| {})
    }

    fn without_interval(pool: &PgPool) -> Self {
        Self::with(pool, |context| {
            context.config.limits.code_interval_per_address =
                RateLimit::rolling("code_interval_per_address", 1, Duration::ZERO);
        })
    }

    fn with(pool: &PgPool, adjust: impl FnOnce(&mut AuthContext)) -> Self {
        let email = Arc::new(InMemoryEmailGateway::default());
        let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
        let mut context = context(pool.clone());
        context.email_gateway = email.clone();
        context.whatsapp_gateway = whatsapp.clone();
        adjust(&mut context);
        Self {
            router: protect(auth_router(context.clone()), &context),
            pool: pool.clone(),
            email,
            whatsapp,
        }
    }

    async fn call(&self, method: &str, path: &str, cookie: &str, body: Value) -> Reply {
        send(self.router.clone(), method, path, cookie, body).await
    }

    async fn sign_up(&self, email: &str, phone: &str) -> Reply {
        self.call("POST", "/sign-ups", "", sign_up_body(email, phone))
            .await
    }

    async fn confirm(&self, channel: &str, cookie: &str, code: &str) -> Reply {
        let path = format!("/sign-ups/current/{channel}/confirm");
        self.call("POST", &path, cookie, json!({ "code": code }))
            .await
    }

    async fn resend(&self, channel: &str, cookie: &str) -> Reply {
        let path = format!("/sign-ups/current/{channel}/codes");
        self.call("POST", &path, cookie, Value::Null).await
    }

    fn email_code(&self) -> String {
        code_in(&self.email.sent().pop().unwrap().text)
    }

    fn phone_code(&self) -> String {
        self.whatsapp.sent().pop().unwrap().1
    }

    async fn execute(&self, sql: &'static str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }
}

async fn send(router: Router, method: &str, path: &str, cookie: &str, body: Value) -> Reply {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(body.to_string()))
        .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4000))));
    let response = router.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    Reply {
        status,
        body: serde_json::from_slice(&bytes).unwrap(),
        cookies: headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|value| value.to_str().unwrap().to_string())
            .collect(),
        has_retry_after: headers.contains_key(header::RETRY_AFTER),
    }
}

fn sign_up_body(email: &str, phone: &str) -> Value {
    json!({
        "name": "Pessoa Inventada",
        "email": email,
        "phone": phone,
        "password": "senhalonga1!",
        "terms": true,
        "terms_version": "0.1"
    })
}

async fn sessions(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM auth.sessions")
        .fetch_one(pool)
        .await
        .unwrap()
}

fn cookie_of(reply: &Reply) -> String {
    reply.cookies[0].split(';').next().unwrap().to_string()
}

fn wrong(code: &str) -> String {
    let first = if code.starts_with('0') { '1' } else { '0' };
    format!("{first}{}", &code[1..])
}

fn without_times(mut body: Value) -> Value {
    for channel in ["email", "phone"] {
        for field in ["code_expires_at", "resend_available_at"] {
            if let Some(time) = body.pointer_mut(&format!("/data/{channel}/{field}")) {
                *time = json!(!time.is_null());
            }
        }
    }
    body
}

#[sqlx::test(migrations = "./migrations")]
async fn the_whole_sign_up_works_over_http(pool: PgPool) {
    let api = Api::new(&pool);
    let created = api.sign_up("Ana@Example.com", "(62) 90000-0000").await;
    let cookie = cookie_of(&created);

    assert_eq!(created.status, 201);
    assert!(cookie.starts_with("__Host-sign_up="));
    assert_eq!(created.cookies.len(), 1);
    assert!(created.cookies[0].ends_with("HttpOnly; Secure; SameSite=Lax"));
    let token = cookie.split_once('=').unwrap().1;
    assert!(!created.body.to_string().contains(token));

    let half = api.confirm("email", &cookie, &api.email_code()).await;
    assert_eq!(half.status, 200);
    assert!(half.cookies.is_empty());
    let resumed = api
        .call("GET", "/sign-ups/current", &cookie, Value::Null)
        .await;
    assert_eq!(resumed.body, half.body);
    assert_eq!(resumed.body["data"]["email"]["state"], "confirmed");
    assert_eq!(resumed.body["data"]["phone"]["state"], "code_sent");
    assert_eq!(resumed.body["data"]["phone"]["address"], "+5562900000000");

    let done = api.confirm("phone", &cookie, &api.phone_code()).await;
    assert_eq!(done.body["data"]["completed"], true);
    assert!(done.cookies[0].starts_with("__Host-sign_up=; Path=/; Max-Age=0"));
    assert!(done.cookies[1].starts_with("__Host-access="));
    assert!(done.cookies[2].starts_with("__Host-refresh="));
    assert_eq!(done.cookies.len(), 3);
    for cookie in &done.cookies {
        assert!(cookie.ends_with("HttpOnly; Secure; SameSite=Lax"));
        let value = cookie.split(['=', ';']).nth(1).unwrap();
        assert!(value.is_empty() || !done.body.to_string().contains(value));
    }
    let access = done.cookies[1].split(';').next().unwrap();
    let me = api.call("GET", "/me", access, Value::Null).await;
    assert_eq!(me.status, 200);
    assert_eq!(me.body["data"]["email"], "Ana@Example.com");
    let finished = api
        .call("GET", "/sign-ups/current", &cookie, Value::Null)
        .await;
    assert_eq!(finished.status, 401);
}

#[sqlx::test(migrations = "./migrations")]
async fn routes_need_a_valid_sign_up_cookie_and_a_known_channel(pool: PgPool) {
    let api = Api::new(&pool);
    let cookie = cookie_of(&api.sign_up("ana@example.com", "62900000000").await);
    for bad in ["", "__Host-sign_up=forged", &format!("{cookie}0")] {
        for (method, path) in [
            ("GET", "/sign-ups/current"),
            ("POST", "/sign-ups/current/email/codes"),
            ("POST", "/sign-ups/current/email/confirm"),
            ("PUT", "/sign-ups/current/phone"),
        ] {
            let reply = api.call(method, path, bad, json!({})).await;
            assert_eq!(reply.status, 401, "{method} {path}");
        }
    }
    assert_eq!(api.resend("sms", &cookie).await.status, 404);
    assert_eq!(api.confirm("sms", &cookie, "123456").await.status, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_missing_field_returns_422_on_itself(pool: PgPool) {
    let api = Api::new(&pool);
    for field in ["name", "email", "phone", "password", "terms"] {
        let mut body = sign_up_body("ana@example.com", "62900000000");
        body.as_object_mut().unwrap().remove(field);
        let reply = api.call("POST", "/sign-ups", "", body).await;
        assert_eq!(reply.status, 422);
        assert_eq!(reply.body["error"]["field"], field);
    }
    for version in [json!(""), json!("0.0"), Value::Null] {
        let mut body = sign_up_body("ana@example.com", "62900000000");
        body["terms_version"] = version;
        assert_eq!(api.call("POST", "/sign-ups", "", body).await.status, 422);
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_email_with_a_login_behaves_exactly_like_a_new_one(pool: PgPool) {
    insert_user(&pool, "ana.silva@gmail.com", "62900000001").await;
    let api = Api::without_interval(&pool);
    let mut flows = Vec::new();
    for (email, phone, has_login) in [
        ("AnaSilva+x@gmail.com", "62900000002", true),
        ("BiaSouza+x@gmail.com", "62900000003", false),
    ] {
        let mut replies = vec![api.sign_up(email, phone).await];
        let cookie = cookie_of(&replies[0]);
        let message = api.email.sent().pop().unwrap();
        assert_eq!(message.text.contains("já tem cadastro"), has_login);
        for link in ["/entrar\n", "/recuperar-senha\n"] {
            assert_eq!(message.text.contains(link), has_login);
        }
        assert_eq!(message.to, email);

        let typed = if has_login {
            "000000".to_string()
        } else {
            wrong(&api.email_code())
        };
        for _ in 0..6 {
            replies.push(api.confirm("email", &cookie, &typed).await);
        }
        replies.push(
            api.call("GET", "/sign-ups/current", &cookie, Value::Null)
                .await,
        );
        replies.push(api.resend("email", &cookie).await);
        api.execute("UPDATE auth.verification_codes SET expires_at = now() - interval '1 minute' WHERE channel = 'email' AND expires_at IS NOT NULL")
            .await;
        replies.push(api.confirm("email", &cookie, &typed).await);
        replies.push(
            api.call("GET", "/sign-ups/current", &cookie, Value::Null)
                .await,
        );
        api.email.refuse(true);
        replies.push(api.resend("email", &cookie).await);
        replies.push(
            api.call("GET", "/sign-ups/current", &cookie, Value::Null)
                .await,
        );
        api.email.refuse(false);
        for _ in 0..4 {
            replies.push(api.resend("email", &cookie).await);
        }
        replies.push(
            api.call("GET", "/sign-ups/current", &cookie, Value::Null)
                .await,
        );
        replies.push(api.confirm("phone", &cookie, &api.phone_code()).await);
        replies.push(
            api.call("GET", "/sign-ups/current", &cookie, Value::Null)
                .await,
        );
        let comparable: Vec<_> = replies
            .into_iter()
            .map(|reply| {
                let body = without_times(reply.body)
                    .to_string()
                    .replace(email, "EMAIL")
                    .replace(&phone[2..], "PHONE");
                (
                    reply.status,
                    body,
                    reply.cookies.len(),
                    reply.has_retry_after,
                )
            })
            .collect();
        flows.push(comparable);
    }
    let statuses: Vec<u16> = flows[0].iter().map(|(status, ..)| *status).collect();
    assert_eq!(
        statuses,
        [
            201, 422, 422, 422, 422, 422, 422, 200, 200, 422, 200, 502, 200, 200, 200, 200, 429,
            200, 200, 200
        ]
    );
    assert_eq!(flows[0], flows[1]);
}

#[sqlx::test(migrations = "./migrations")]
async fn even_the_right_guess_never_confirms_an_email_that_has_a_login(pool: PgPool) {
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let api = Api::new(&pool);
    let cookie = cookie_of(&api.sign_up("ana@example.com", "62900000002").await);
    let (id, user_id): (Uuid, Uuid) =
        sqlx::query_as("SELECT id, user_id FROM auth.verification_codes WHERE channel = 'email'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let hash = crate::test_support::secrets().hash(
        crate::application::ports::HashPurpose::Code("sign_up_email"),
        &format!("{id}:ana@example.com:123456"),
    );
    sqlx::query("UPDATE auth.verification_codes SET code_hash = $1 WHERE id = $2")
        .bind(hash)
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

    let reply = api.confirm("email", &cookie, "123456").await;

    assert_eq!(reply.body["error"]["code"], "code_invalid");
    let verified: bool =
        sqlx::query_scalar("SELECT email_verified_at IS NOT NULL FROM auth.users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!verified);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unfinished_sign_up_reserves_neither_email_nor_phone(pool: PgPool) {
    let api = Api::without_interval(&pool);
    let abandoned = cookie_of(&api.sign_up("typo@example.com", "62900000000").await);
    let confirmed = api.confirm("phone", &abandoned, &api.phone_code()).await;
    assert_eq!(confirmed.status, 200);

    let cookie = cookie_of(&api.sign_up("ana@example.com", "62900000000").await);
    api.confirm("email", &cookie, &api.email_code()).await;
    let done = api.confirm("phone", &cookie, &api.phone_code()).await;

    assert_eq!(done.body["data"]["completed"], true);
    let released = api
        .call("GET", "/sign-ups/current", &abandoned, Value::Null)
        .await;
    assert_eq!(released.body["data"]["phone"]["state"], "in_use");

    let resent = api.resend("phone", &abandoned).await;
    assert_eq!(resent.status, 200);
    let refused = api.confirm("phone", &abandoned, &api.phone_code()).await;
    assert_eq!(refused.status, 422);
    assert_eq!(refused.body["error"]["field"], "phone");
}

#[sqlx::test(migrations = "./migrations")]
async fn twenty_simultaneous_attempts_never_exceed_the_limit_or_reuse_a_code(pool: PgPool) {
    let api = Api::new(&pool);
    let cookie = cookie_of(&api.sign_up("ana@example.com", "62900000000").await);
    let burst = async |channel: &'static str, code: String| {
        let mut attempts = JoinSet::new();
        for _ in 0..20 {
            let (router, cookie, code) = (api.router.clone(), cookie.clone(), code.clone());
            attempts.spawn(async move {
                let path = format!("/sign-ups/current/{channel}/confirm");
                send(router, "POST", &path, &cookie, json!({ "code": code })).await
            });
        }
        attempts.join_all().await
    };

    let right = burst("email", api.email_code()).await;
    let wrong = burst("phone", wrong(&api.phone_code())).await;

    assert_eq!(right.iter().filter(|reply| reply.status == 200).count(), 1);
    let invalid = |reply: &&Reply| reply.body["error"]["code"] == "code_invalid";
    assert_eq!(wrong.iter().filter(invalid).count(), 4);
    let attempts: i32 =
        sqlx::query_scalar("SELECT attempts FROM auth.verification_codes WHERE channel = 'phone'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(attempts, 5);
    let still_dead = api.confirm("phone", &cookie, &api.phone_code()).await;
    assert_eq!(still_dead.body["error"]["code"], "code_blocked");
}

#[sqlx::test(migrations = "./migrations")]
async fn simultaneous_sends_never_exceed_the_spending_ceiling(pool: PgPool) {
    let api = Api::with(&pool, |context| {
        context.config.phone_code_budget.daily_ceiling_cents = 300;
        context.config.phone_code_budget.unit_price_mills = 1_000.try_into().unwrap();
        context.config.phone_code_budget.alert_email = Email::parse("alerta@example.com").ok();
        context.config.limits.sign_ups_per_ip = RateLimit::daily("sign_ups_per_ip", 100);
        context.config.limits.codes_per_ip = RateLimit::daily("codes_per_ip", 100);
    });
    let mut sign_ups = JoinSet::new();
    for index in 0..20 {
        let router = api.router.clone();
        sign_ups.spawn(async move {
            let body = sign_up_body(
                &format!("ana{index}@example.com"),
                &format!("629000000{index:02}"),
            );
            send(router, "POST", "/sign-ups", "", body).await.status
        });
    }

    assert_eq!(sign_ups.join_all().await, vec![201; 20]);
    assert_eq!(api.whatsapp.sent().len(), 3);
    let alerts = api
        .email
        .sent()
        .iter()
        .filter(|message| message.to == "alerta@example.com")
        .count();
    assert_eq!(alerts, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn plain_codes_and_passwords_are_in_no_table(pool: PgPool) {
    let api = Api::new(&pool);
    let created = api.sign_up("ana@example.com", "62900000000").await;
    let codes = [api.email_code(), api.phone_code()];
    let stored: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT c.code_hash, u.password_hash, u.terms_version \
         FROM auth.verification_codes c JOIN auth.users u ON u.id = c.user_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(stored.len(), 2);
    for (code_hash, _, terms_version) in &stored {
        assert_eq!(code_hash.len(), 64);
        assert_eq!(terms_version.as_deref(), Some("0.1"));
        for code in &codes {
            assert_ne!(code_hash, code);
        }
    }
    for code in codes {
        for field in ["email", "phone"] {
            let channel = &created.body["data"][field];
            assert!(channel.get("code").is_none());
            assert_ne!(channel["address"], json!(code));
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn marketing_consent_is_optional_dated_and_revocable(pool: PgPool) {
    let api = Api::new(&pool);
    let mut body = sign_up_body("ana@example.com", "62900000000");
    body["marketing_consent"] = json!(true);
    let outdated = api.call("POST", "/sign-ups", "", body.clone()).await;
    assert_eq!(outdated.status, 422);
    assert_eq!(outdated.body["error"]["field"], "marketing_consent");
    body["marketing_consent_version"] = json!("0.1");
    api.call("POST", "/sign-ups", "", body).await;
    api.sign_up("bia@example.com", "62900000001").await;
    let users: Vec<(Uuid, bool, bool)> = sqlx::query_as(
        "SELECT id, marketing_consented_at IS NOT NULL, terms_accepted_at IS NOT NULL \
         FROM auth.users ORDER BY email",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(users[0].1 && !users[1].1);
    assert!(users.iter().all(|(_, _, accepted)| *accepted));

    let path = "/marketing-consent";
    assert_eq!(api.call("GET", path, "", Value::Null).await.status, 401);
    let signed_in = |index: usize| {
        api.router.clone().layer(Extension(SignedInUser {
            user_id: users[index].0,
            session_id: Uuid::now_v7(),
        }))
    };
    let granted = send(signed_in(0), "GET", path, "", Value::Null).await;
    assert_eq!(granted.body["data"]["granted"], true);
    assert_eq!(granted.body["data"]["version"], "0.1");
    assert!(granted.body["data"]["granted_at"].is_string());

    let revoked = send(signed_in(0), "PUT", path, "", json!({ "granted": false })).await;
    assert_eq!(
        revoked.body,
        json!({ "data": { "granted": false, "version": null, "granted_at": null } })
    );
    let kept: bool = sqlx::query_scalar(
        "SELECT marketing_consented_at < marketing_revoked_at FROM auth.users WHERE id = $1",
    )
    .bind(users[0].0)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(kept);
    let given = send(
        signed_in(1),
        "PUT",
        path,
        "",
        json!({ "granted": true, "version": "0.1" }),
    )
    .await;
    assert_eq!(given.body["data"]["granted"], true);
    let missing = send(signed_in(1), "PUT", path, "", json!({})).await;
    assert_eq!(missing.status, 422);
}

#[sqlx::test(migrations = "./migrations")]
async fn consent_enters_the_record_of_the_person_and_no_account(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let user_id = insert_user(&pool, "ana@example.com", "62900000000").await;
    let workspace_id = Uuid::now_v7();
    let api = Api::new(&pool);
    let router = api
        .router
        .clone()
        .layer(Extension(Actor::new(
            user_id,
            workspace_id,
            vec![],
            Channel::Web,
        )))
        .layer(Extension(SignedInUser {
            user_id,
            session_id: Uuid::now_v7(),
        }));
    for granted in [true, true, false] {
        let body = json!({ "granted": granted, "version": "0.1" });
        let reply = send(router.clone(), "PUT", "/marketing-consent", "", body).await;
        assert_eq!(reply.status, 200);
    }

    assert_eq!(
        person_events(&pool, user_id).await,
        ["marketing_consent_granted", "marketing_consent_withdrawn"]
    );
    let published: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(published, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_sign_ups_confirming_the_same_phone_at_once_give_it_to_only_one(pool: PgPool) {
    for _ in 0..5 {
        sqlx::query("TRUNCATE auth.verification_codes, auth.users, auth.rate_limits CASCADE")
            .execute(&pool)
            .await
            .unwrap();
        let api = Api::without_interval(&pool);
        let mut contenders = Vec::new();
        for email in ["ana@example.com", "bia@example.com"] {
            let cookie = cookie_of(&api.sign_up(email, "62900000000").await);
            let phone_code = api.phone_code();
            let email_code = api.email_code();
            assert_eq!(api.confirm("email", &cookie, &email_code).await.status, 200);
            contenders.push((cookie, phone_code));
        }

        let mut confirms = JoinSet::new();
        for (cookie, code) in contenders {
            let router = api.router.clone();
            confirms.spawn(async move {
                let path = "/sign-ups/current/phone/confirm";
                send(router, "POST", path, &cookie, json!({ "code": code })).await
            });
        }
        let mut statuses: Vec<u16> = confirms
            .join_all()
            .await
            .into_iter()
            .map(|reply| reply.status)
            .collect();
        statuses.sort_unstable();

        assert_eq!(statuses, vec![200, 422]);
        let holders: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.users WHERE phone = '+5562900000000' AND phone_verified_at IS NOT NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(holders, 1);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_old_sign_up_cookie_never_opens_a_session_again(pool: PgPool) {
    let api = Api::new(&pool);
    let cookie = cookie_of(&api.sign_up("ana@example.com", "62900000000").await);
    let (email_code, phone_code) = (api.email_code(), api.phone_code());
    api.confirm("email", &cookie, &email_code).await;
    api.confirm("phone", &cookie, &phone_code).await;

    for (method, path, body) in [
        ("GET", "/sign-ups/current", Value::Null),
        ("POST", "/sign-ups/current/email/codes", Value::Null),
        (
            "POST",
            "/sign-ups/current/email/confirm",
            json!({ "code": email_code }),
        ),
        (
            "POST",
            "/sign-ups/current/phone/confirm",
            json!({ "code": phone_code }),
        ),
        (
            "PUT",
            "/sign-ups/current/phone",
            json!({ "phone": "62900000001" }),
        ),
        ("GET", "/me", Value::Null),
    ] {
        let reply = api.call(method, path, &cookie, body).await;
        assert_eq!(reply.status, 401, "{method} {path}");
        assert!(reply.cookies.is_empty(), "{method} {path}");
    }
    assert_eq!(sessions(&pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn confirming_both_channels_at_once_opens_exactly_one_session(pool: PgPool) {
    let api = Api::new(&pool);
    for index in 0..10 {
        let email = format!("ana{index}@example.com");
        let created = api.sign_up(&email, &format!("6290000000{index}")).await;
        let cookie = cookie_of(&created);
        let (email_code, phone_code) = (api.email_code(), api.phone_code());

        let (by_email, by_phone) = tokio::join!(
            api.confirm("email", &cookie, &email_code),
            api.confirm("phone", &cookie, &phone_code),
        );

        assert_eq!((by_email.status, by_phone.status), (200, 200));
        let mut opened = [&by_email, &by_phone].map(|reply| {
            let completed = reply.body["data"]["completed"] == true;
            assert_eq!(reply.cookies.len(), if completed { 3 } else { 0 });
            completed
        });
        opened.sort_unstable();
        assert_eq!(opened, [false, true]);
        assert_eq!(sessions(&pool).await, index + 1);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn writes_from_another_origin_are_refused_and_change_nothing(pool: PgPool) {
    let api = Api::new(&pool);
    let cookie = cookie_of(&api.sign_up("ana@example.com", "62900000000").await);
    let sent = (api.email.sent().len(), api.whatsapp.sent().len());
    for (method, path) in [
        ("POST", "/sign-ups"),
        ("POST", "/sign-ups/current/email/codes"),
        ("POST", "/sign-ups/current/phone/confirm"),
        ("PUT", "/sign-ups/current/phone"),
        ("PUT", "/marketing-consent"),
    ] {
        for site in [Some("cross-site"), Some("same-site"), None] {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(site) = site {
                request = request.header("sec-fetch-site", site);
            }
            let body = sign_up_body("bia@example.com", "62900000001").to_string();
            let response = api
                .router
                .clone()
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), 403, "{method} {path} {site:?}");
        }
    }
    assert_eq!((api.email.sent().len(), api.whatsapp.sent().len()), sent);
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(users, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_password_ends_the_sign_up_in_progress_until_the_next_sign_in(pool: PgPool) {
    let api = Api::new(&pool);
    let created = api.sign_up("ana@example.com", "62900000000").await;
    let old = cookie_of(&created);
    let confirmed = api.confirm("email", &old, &api.email_code()).await;
    assert_eq!(confirmed.status, 200);
    let password = Password::new("outrasenha2?".into()).unwrap();
    let password_hash = context(pool.clone())
        .password_hasher
        .hash(&password)
        .await
        .unwrap();
    sqlx::query("UPDATE auth.users SET password_hash = $1")
        .bind(password_hash)
        .execute(&pool)
        .await
        .unwrap();

    let phone = json!({ "phone": "62900000009" });
    for (method, path, body) in [
        ("GET", "/sign-ups/current", Value::Null),
        ("POST", "/sign-ups/current/phone/codes", Value::Null),
        ("PUT", "/sign-ups/current/phone", phone),
    ] {
        let refused = api.call(method, path, &old, body).await;
        assert_eq!(refused.status, 401, "{method} {path}");
    }
    let refused = api.confirm("phone", &old, &api.phone_code()).await;
    assert_eq!(refused.status, 401);
    assert_eq!(sessions(&pool).await, 0);

    let body = json!({ "email": "ana@example.com", "password": "outrasenha2?" });
    let signed_in = api.call("POST", "/sign-in", "", body).await;
    assert_eq!(signed_in.body["data"]["status"], "verification_required");
    let done = api
        .confirm("phone", &cookie_of(&signed_in), &api.phone_code())
        .await;
    assert_eq!(done.body["data"]["completed"], true);
}
