use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::task::JoinSet;
use tower::ServiceExt;

use super::*;
use crate::application::gateways::{EmailMessage, InMemoryEmailGateway, InMemoryWhatsAppGateway};
use crate::application::usecases::notice::send_due::SendDueNoticesUseCase;
use crate::enterprise::value_objects::{RateLimit, Role};
use crate::infra::http::{protect, router as auth_router};
use crate::infra::jobs::notices;
use crate::test_support::{
    code_in, context, insert_member, insert_user, insert_workspace, person_events,
};

const PASSWORD: &str = "senhalonga1!";
const SAME_ORIGIN: &str = "same-origin";

#[derive(Clone)]
struct Client {
    router: Router,
    emails: Arc<InMemoryEmailGateway>,
    whatsapp: Arc<InMemoryWhatsAppGateway>,
    notices: Arc<SendDueNoticesUseCase>,
}

struct Reply {
    status: u16,
    body: Value,
    cookies: String,
    has_retry_after: bool,
}

impl Reply {
    fn error(&self) -> (u16, &str, &str) {
        let text = |field| self.body["error"][field].as_str().unwrap_or_default();
        (self.status, text("code"), text("field"))
    }
}

impl Client {
    fn new(pool: &PgPool) -> Self {
        Self::with(pool, |_| {})
    }

    fn without_interval(pool: &PgPool) -> Self {
        Self::with(pool, |context| {
            context.config.limits.code_interval_per_address =
                RateLimit::rolling("code_interval_per_address", 1, time::Duration::ZERO);
        })
    }

    fn with(pool: &PgPool, adjust: impl FnOnce(&mut AuthContext)) -> Self {
        let emails = Arc::new(InMemoryEmailGateway::default());
        let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
        let mut context = context(pool.clone());
        context.email_gateway = emails.clone();
        context.whatsapp_gateway = whatsapp.clone();
        adjust(&mut context);
        Self {
            router: protect(auth_router(context.clone()), &context),
            notices: Arc::new(notices(&context)),
            emails,
            whatsapp,
        }
    }

    async fn send(&self, method: &str, uri: &str, cookies: &str, site: &str, body: Value) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("sec-fetch-site", site)
            .header(header::COOKIE, cookies)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let peer = SocketAddr::from(([192, 0, 2, 1], 4000));
        request.extensions_mut().insert(ConnectInfo(peer));
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let cookies: Vec<&str> = headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|cookie| cookie.to_str().unwrap().split(';').next().unwrap())
            .collect();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            cookies: cookies.join("; "),
            has_retry_after: headers.contains_key(header::RETRY_AFTER),
        }
    }

    async fn sign_in(&self, email: &str) -> Reply {
        let body = json!({ "email": email, "password": PASSWORD });
        self.send("POST", "/sign-in", "", SAME_ORIGIN, body).await
    }

    async fn start(&self, cookies: &str, channel: &str, address: &str) -> Reply {
        let body = json!({ channel: address, "current_password": PASSWORD });
        let uri = format!("/contact-changes/{channel}");
        self.send("PUT", &uri, cookies, SAME_ORIGIN, body).await
    }

    async fn resend(&self, cookies: &str, channel: &str) -> Reply {
        let uri = format!("/contact-changes/{channel}/codes");
        self.send("POST", &uri, cookies, SAME_ORIGIN, Value::Null)
            .await
    }

    async fn confirm(&self, cookies: &str, channel: &str, code: &str) -> Reply {
        let uri = format!("/contact-changes/{channel}/confirm");
        self.send("POST", &uri, cookies, SAME_ORIGIN, json!({ "code": code }))
            .await
    }

    async fn contacts(&self, cookies: &str) -> (String, String) {
        let me = self
            .send("GET", "/me", cookies, SAME_ORIGIN, Value::Null)
            .await;
        assert_eq!(me.status, 200);
        let text = |field| me.body["data"][field].as_str().unwrap().to_string();
        (text("email"), text("phone"))
    }

    fn email_code(&self) -> String {
        code_in(&self.emails.sent().pop().unwrap().text)
    }

    fn phone_code(&self) -> String {
        self.whatsapp.sent().pop().unwrap().1
    }

    async fn recovery_token(&self, email: &str) -> String {
        let body = json!({ "email": email });
        let requested = self
            .send("POST", "/password-recoveries", "", SAME_ORIGIN, body)
            .await;
        assert_eq!(requested.status, 204);
        for _ in 0..500 {
            let mut links = self.emails.sent();
            links.retain(|message| message.to == email && message.text.contains("#token="));
            if let Some(link) = links.pop() {
                let (_, token) = link.text.split_once("#token=").unwrap();
                return token.lines().next().unwrap().to_string();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the link was not sent");
    }

    async fn reset(&self, token: &str) -> Reply {
        let body = json!({ "token": token, "password": "outrasenha2?" });
        self.send("POST", "/password-resets", "", SAME_ORIGIN, body)
            .await
    }

    async fn notice(&self, subject: &str) -> EmailMessage {
        for _ in 0..500 {
            self.notices.handle().await.unwrap();
            let mut notices = self.emails.sent();
            notices.retain(|message| message.subject == subject);
            if let Some(notice) = notices.pop() {
                assert!(notices.is_empty());
                return notice;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the notice was not sent");
    }
}

fn wrong(code: &str) -> String {
    let first = if code.starts_with('0') { '1' } else { '0' };
    format!("{first}{}", &code[1..])
}

#[sqlx::test(migrations = "./migrations")]
async fn the_old_email_works_until_the_code_and_receives_the_notice(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    let client = Client::new(&pool);
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let workspace = insert_workspace(&pool, "52998224725").await;
    insert_member(&pool, workspace, ana, Role::Owner).await;
    let cookies = client.sign_in("ana@example.com").await.cookies;

    let started = client.start(&cookies, "email", "Nova@Example.com").await;
    assert_eq!(started.status, 200);
    assert_eq!(started.body["data"]["address"], "Nova@Example.com");
    assert!(started.body["data"]["code_expires_at"].is_string());
    assert!(started.body["data"]["resend_available_at"].is_string());
    let message = client.emails.sent().pop().unwrap();
    assert_eq!(message.to, "Nova@Example.com");
    let code = client.email_code();
    assert_eq!(client.contacts(&cookies).await.0, "ana@example.com");
    assert_eq!(client.sign_in("ana@example.com").await.status, 200);
    assert_eq!(client.sign_in("nova@example.com").await.status, 401);

    let confirmed = client.confirm(&cookies, "email", &code).await;
    assert_eq!(confirmed.status, 200);
    assert_eq!(
        confirmed.body,
        json!({ "data": { "email": "Nova@Example.com", "phone": "+5562900000001" } })
    );
    assert_eq!(client.contacts(&cookies).await.0, "Nova@Example.com");
    assert_eq!(client.sign_in("ana@example.com").await.status, 401);
    assert_eq!(client.sign_in("nova@example.com").await.status, 200);
    let notice = client
        .notice("O e-mail do seu acesso ao Imobflix mudou")
        .await;
    assert_eq!(notice.to, "ana@example.com");
    assert!(!notice.text.to_lowercase().contains("nova@example.com"));
    let previous: Vec<(uuid::Uuid, String)> =
        sqlx::query_as("SELECT user_id, email FROM auth.previous_emails")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(previous, [(ana, "ana@example.com".to_string())]);

    let mut events = person_events(&pool, ana).await;
    events.retain(|event| event != "session_started");
    assert_eq!(events, ["email_changed"]);
    assert_eq!(client.confirm(&cookies, "email", &code).await.status, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_phone_change_notifies_the_current_email(pool: PgPool) {
    let client = Client::new(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;

    let started = client.start(&cookies, "phone", "(62) 90000-0009").await;
    assert_eq!(started.body["data"]["address"], "+5562900000009");
    assert_eq!(client.whatsapp.sent()[0].0, "+5562900000009");
    assert_eq!(client.contacts(&cookies).await.1, "+5562900000001");

    let confirmed = client
        .confirm(&cookies, "phone", &client.phone_code())
        .await;
    assert_eq!(confirmed.body["data"]["phone"], "+5562900000009");
    assert_eq!(client.contacts(&cookies).await.1, "+5562900000009");
    let notice = client
        .notice("O celular do seu acesso ao Imobflix mudou")
        .await;
    assert_eq!(notice.to, "ana@example.com");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_email_with_another_login_behaves_like_a_free_one(pool: PgPool) {
    let client = Client::without_interval(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    let mut runs = Vec::new();
    for address in ["livre@example.com", "bia@example.com"] {
        let mut replies = vec![client.start(&cookies, "email", address).await];
        let message = client.emails.sent().pop().unwrap();
        assert_eq!(message.to, address);
        let has_code = message.text.contains("Seu código");
        assert_eq!(has_code, address == "livre@example.com");
        assert_eq!(message.text.contains("/entrar\n"), !has_code);
        replies.push(client.resend(&cookies, "email").await);
        let typed = if has_code {
            wrong(&client.email_code())
        } else {
            "000000".into()
        };
        for _ in 0..6 {
            replies.push(client.confirm(&cookies, "email", &typed).await);
        }
        for _ in 0..4 {
            replies.push(client.resend(&cookies, "email").await);
        }
        let seen: Vec<(u16, String, bool)> = replies
            .into_iter()
            .map(|mut reply| {
                if let Some(data) = reply.body["data"].as_object_mut() {
                    for field in ["code_expires_at", "resend_available_at"] {
                        let is_set = !data[field].is_null();
                        data.insert(field.into(), is_set.into());
                    }
                }
                let body = reply.body.to_string().replace(address, "address");
                (reply.status, body, reply.has_retry_after)
            })
            .collect();
        runs.push(seen);
    }
    assert_eq!(runs[0], runs[1]);
    let statuses: Vec<u16> = runs[0].iter().map(|(status, ..)| *status).collect();
    assert_eq!(
        statuses,
        [200, 200, 422, 422, 422, 422, 422, 422, 200, 200, 200, 429]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_phone_in_use_is_told_only_after_the_right_code(pool: PgPool) {
    let client = Client::new(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;

    assert_eq!(
        client.start(&cookies, "phone", "62900000002").await.status,
        200
    );
    let code = client.phone_code();
    let invalid = client.confirm(&cookies, "phone", &wrong(&code)).await;
    assert_eq!(invalid.error(), (422, "code_invalid", "code"));
    let in_use = client.confirm(&cookies, "phone", &code).await;
    assert_eq!(in_use.error(), (422, "validation_error", "phone"));
    assert_eq!(client.contacts(&cookies).await.1, "+5562900000001");
    assert_eq!(client.resend(&cookies, "phone").await.status, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_wrong_password_changes_nothing_and_keeps_the_session(pool: PgPool) {
    let client = Client::new(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    for (channel, address) in [("email", "nova@example.com"), ("phone", "62900000009")] {
        let uri = format!("/contact-changes/{channel}");
        for body in [
            json!({ channel: address, "current_password": "errada" }),
            json!({ channel: address }),
        ] {
            let refused = client.send("PUT", &uri, &cookies, SAME_ORIGIN, body).await;
            assert_eq!(
                refused.error(),
                (422, "validation_error", "current_password")
            );
        }
        assert_eq!(client.resend(&cookies, channel).await.status, 404);
    }
    assert!(client.emails.sent().is_empty() && client.whatsapp.sent().is_empty());
    assert_eq!(client.contacts(&cookies).await.0, "ana@example.com");
}

#[sqlx::test(migrations = "./migrations")]
async fn phone_codes_share_the_daily_spending_ceiling_with_sign_up(pool: PgPool) {
    let client = Client::with(&pool, |context| {
        context.config.phone_code_budget.daily_ceiling_cents = 100;
        context.config.phone_code_budget.unit_price_mills = NonZeroU32::new(1_000).unwrap();
    });
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    let sign_up = json!({
        "name": "Pessoa Inventada", "email": "caio@example.com", "phone": "62900000003",
        "password": PASSWORD, "terms": true, "terms_version": "0.1"
    });
    let signed_up = client
        .send("POST", "/sign-ups", "", SAME_ORIGIN, sign_up)
        .await;
    assert_eq!(signed_up.status, 201);
    assert_eq!(client.whatsapp.sent().len(), 1);

    for reply in [
        client.start(&cookies, "phone", "62900000009").await,
        client.resend(&cookies, "phone").await,
    ] {
        assert_eq!(reply.error().0, 429);
        assert_eq!(reply.error().1, "sending_unavailable");
        assert!(reply.has_retry_after);
    }
    assert_eq!(client.whatsapp.sent().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_change_belongs_to_one_signed_in_session(pool: PgPool) {
    let client = Client::new(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    let ana = client.sign_in("ana@example.com").await.cookies;
    let started = client.start(&ana, "email", "nova@example.com").await;
    assert_eq!(started.status, 200);
    let code = client.email_code();

    let other_session = client.sign_in("ana@example.com").await.cookies;
    let bia = client.sign_in("bia@example.com").await.cookies;
    for (cookies, status) in [(&other_session, 404), (&bia, 404), (&String::new(), 401)] {
        let confirmed = client.confirm(cookies, "email", &code).await;
        assert_eq!(confirmed.status, status);
        assert_eq!(client.resend(cookies, "email").await.status, status);
    }
    assert_eq!(client.start("", "email", "x@example.com").await.status, 401);
    assert_eq!(client.confirm(&ana, "sms", &code).await.status, 404);
    for (method, uri) in [
        ("PUT", "/contact-changes/email"),
        ("PUT", "/contact-changes/phone"),
        ("POST", "/contact-changes/email/codes"),
        ("POST", "/contact-changes/email/confirm"),
    ] {
        let forged = client
            .send(method, uri, &ana, "cross-site", json!({ "code": code }))
            .await;
        assert_eq!(forged.status, 403);
    }
    assert_eq!(client.contacts(&ana).await.0, "ana@example.com");
    assert_eq!(client.confirm(&ana, "email", &code).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn simultaneous_requests_neither_reuse_a_code_nor_pass_the_limits(pool: PgPool) {
    let client = Client::new(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    client.start(&cookies, "email", "nova@example.com").await;
    let code = client.email_code();
    let mut confirmations = JoinSet::new();
    let mut resends = JoinSet::new();
    for _ in 0..4 {
        let (client, cookies, code) = (client.clone(), cookies.clone(), code.clone());
        confirmations.spawn(async move { client.confirm(&cookies, "email", &code).await.status });
    }
    let confirmed = confirmations.join_all().await;
    let successes = confirmed.iter().filter(|status| **status == 200).count();
    assert_eq!(successes, 1, "{confirmed:?}");
    client
        .notice("O e-mail do seu acesso ao Imobflix mudou")
        .await;

    for _ in 0..20 {
        let (client, cookies) = (client.clone(), cookies.clone());
        resends.spawn(async move { client.start(&cookies, "phone", "62900000009").await.status });
    }
    let started = resends.join_all().await;
    assert_eq!(started.iter().filter(|status| **status == 200).count(), 1);
    assert_eq!(client.whatsapp.sent().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_expired_code_can_be_replaced_until_the_change_itself_expires(pool: PgPool) {
    let client = Client::without_interval(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    client.start(&cookies, "email", "nova@example.com").await;
    let execute = async |sql: &'static str| sqlx::query(sql).execute(&pool).await.unwrap();

    execute("UPDATE auth.verification_codes SET expires_at = now() - interval '1 minute'").await;
    let expired = client
        .confirm(&cookies, "email", &client.email_code())
        .await;
    assert_eq!(expired.error(), (422, "code_expired", "code"));
    assert_eq!(client.resend(&cookies, "email").await.status, 200);

    let code = client.email_code();
    execute("UPDATE auth.contact_changes SET created_at = now() - interval '31 minutes'").await;
    assert_eq!(client.confirm(&cookies, "email", &code).await.status, 404);
    assert_eq!(client.resend(&cookies, "email").await.status, 404);
    assert_eq!(client.contacts(&cookies).await.0, "ana@example.com");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_notice_that_cannot_be_sent_does_not_undo_the_change(pool: PgPool) {
    let client = Client::new(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    client.start(&cookies, "phone", "62900000009").await;
    let code = client.phone_code();
    client.emails.refuse(true);

    assert_eq!(client.confirm(&cookies, "phone", &code).await.status, 200);
    assert_eq!(client.contacts(&cookies).await.1, "+5562900000009");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_client_that_disconnects_cannot_suppress_the_notice(pool: PgPool) {
    let client = Client::new(&pool);
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    client.start(&cookies, "email", "nova@example.com").await;
    let code = client.email_code();
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR UPDATE")
        .bind(ana)
        .execute(&mut *lock)
        .await
        .unwrap();

    let request = tokio::spawn({
        let (client, cookies) = (client.clone(), cookies.clone());
        async move { client.confirm(&cookies, "email", &code).await.status }
    });
    let mut is_storing = false;
    for _ in 0..500 {
        is_storing = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if is_storing {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(is_storing);
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    lock.rollback().await.unwrap();

    let notice = client
        .notice("O e-mail do seu acesso ao Imobflix mudou")
        .await;
    assert_eq!(notice.to, "ana@example.com");
    assert_eq!(client.contacts(&cookies).await.0, "nova@example.com");
}

#[sqlx::test(migrations = "./migrations")]
async fn changing_the_email_kills_a_pending_recovery_link(pool: PgPool) {
    let client = Client::new(&pool);
    insert_user(&pool, "ana@example.com", "62900000001").await;
    let cookies = client.sign_in("ana@example.com").await.cookies;
    let old_link = client.recovery_token("ana@example.com").await;

    client.start(&cookies, "email", "nova@example.com").await;
    let code = client.email_code();
    assert_eq!(client.confirm(&cookies, "email", &code).await.status, 200);

    assert_eq!(client.reset(&old_link).await.status, 404);
    assert_eq!(client.sign_in("nova@example.com").await.status, 200);
    let new_link = client.recovery_token("nova@example.com").await;
    assert_eq!(client.reset(&new_link).await.status, 204);
}
