use std::net::SocketAddr;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::task::JoinSet;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::gateways::{EmailMessage, InMemoryEmailGateway};
use crate::application::usecases::notice::send_due::SendDueNoticesUseCase;
use crate::enterprise::value_objects::Role;
use crate::infra::http::session::tests::others_fail;
use crate::infra::http::{protect, router as auth_router};
use crate::infra::jobs::notices;
use crate::test_support::{
    context, insert_member, insert_unverified_user, insert_user, insert_workspace, person_events,
};

const OLD: &str = "senhalonga1!";
const NEW: &str = "outrasenha2?";

#[derive(Clone)]
struct Client {
    router: Router,
    emails: Arc<InMemoryEmailGateway>,
    notices: Arc<SendDueNoticesUseCase>,
}

#[derive(Debug, PartialEq)]
struct Reply {
    status: u16,
    body: Value,
    cookies: String,
}

impl Client {
    fn new(pool: &PgPool) -> Self {
        let emails = Arc::new(InMemoryEmailGateway::default());
        let mut context = context(pool.clone());
        context.email_gateway = emails.clone();
        Self {
            router: protect(auth_router(context.clone()), &context),
            notices: Arc::new(notices(&context)),
            emails,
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
        let cookies: Vec<String> = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|cookie| cookie.to_str().unwrap().split(';').next().unwrap().into())
            .collect();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            cookies: cookies.join("; "),
        }
    }

    async fn sign_in(&self, password: &str) -> Reply {
        let body = json!({ "email": "ana@example.com", "password": password });
        self.send("POST", "/sign-in", "", "same-origin", body).await
    }

    async fn is_signed_in(&self, cookies: &str) -> bool {
        let me = self.send("GET", "/me", cookies, "same-origin", Value::Null);
        me.await.status == 200
    }

    async fn change(&self, cookies: &str, current: &str, new: &str) -> Reply {
        let body = json!({ "current_password": current, "password": new });
        self.send("PUT", "/password", cookies, "same-origin", body)
            .await
    }

    async fn request_recovery(&self, email: &str) -> Reply {
        let body = json!({ "email": email });
        self.send("POST", "/password-recoveries", "", "same-origin", body)
            .await
    }

    async fn recovery_token(&self) -> String {
        let already_sent = self.links().len();
        assert_eq!(self.request_recovery("ana@example.com").await.status, 204);
        self.next_link(already_sent).await
    }

    fn links(&self) -> Vec<EmailMessage> {
        let mut messages = self.emails.sent();
        messages.retain(|message| message.text.contains("#token="));
        messages
    }

    async fn next_link(&self, already_sent: usize) -> String {
        for _ in 0..500 {
            if let Some(message) = self.links().get(already_sent) {
                let (_, rest) = message.text.split_once("#token=").unwrap();
                return rest.lines().next().unwrap().to_string();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the link was not sent");
    }

    async fn notices(&self, expected: usize) -> Vec<EmailMessage> {
        let mut notices = Vec::new();
        for _ in 0..500 {
            self.notices.handle().await.unwrap();
            notices = self.emails.sent();
            notices.retain(|message| message.subject == "Sua senha do Imobflix foi alterada");
            if notices.len() >= expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        notices
    }

    async fn reset(&self, token: &str, password: &str) -> Reply {
        let body = json!({ "token": token, "password": password });
        self.send("POST", "/password-resets", "", "same-origin", body)
            .await
    }
}

async fn database(pool: &PgPool) -> Uuid {
    shared_kernel::migrate(pool).await.unwrap();
    insert_user(pool, "ana@example.com", "62900000001").await
}

#[sqlx::test(migrations = "./migrations")]
async fn changing_ends_the_other_sessions_and_pending_links_and_keeps_the_current(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let laptop = client.sign_in(OLD).await.cookies;
    let phone = client.sign_in(OLD).await.cookies;
    let token = client.recovery_token().await;

    let changed = client.change(&laptop, OLD, NEW).await;

    assert_eq!(changed.status, 204);
    assert!(changed.cookies.starts_with("__Host-known_browser="));
    assert!(!changed.cookies.contains("; "), "no session cookie");
    assert!(client.is_signed_in(&laptop).await);
    assert!(!client.is_signed_in(&phone).await);
    let refresh = |cookies: String| {
        let client = client.clone();
        async move {
            let uri = "/sessions/refresh";
            let reply = client.send("POST", uri, &cookies, "same-origin", Value::Null);
            reply.await.status
        }
    };
    assert_eq!(refresh(phone).await, 401);
    assert_eq!(refresh(laptop).await, 204);
    assert_eq!(client.sign_in(OLD).await.status, 401);
    assert_eq!(client.sign_in(NEW).await.status, 200);
    assert_eq!(client.reset(&token, "terceirasenha3#").await.status, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_wrong_current_password_counts_as_a_failed_sign_in_and_keeps_the_session(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    let other = client.sign_in(OLD).await.cookies;

    for _ in 0..5 {
        let refused = client.change(&session, "errada1!errada", NEW).await;
        assert_eq!(refused.status, 422);
        assert_eq!(refused.body["error"]["field"], "current_password");
        assert_eq!(refused.body["error"]["message"], "Senha incorreta.");
    }

    assert_eq!(client.change(&session, OLD, NEW).await.status, 429);
    assert_eq!(client.sign_in(OLD).await.status, 429);
    assert!(client.is_signed_in(&session).await && client.is_signed_in(&other).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn parallel_wrong_passwords_never_pass_the_limit(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    let mut attempts = JoinSet::new();
    for _ in 0..20 {
        let (client, session) = (client.clone(), session.clone());
        attempts.spawn(async move { client.change(&session, "errada1!errada", NEW).await.status });
    }
    let statuses = attempts.join_all().await;

    assert_eq!(statuses.iter().filter(|status| **status == 422).count(), 5);
    assert_eq!(statuses.iter().filter(|status| **status == 429).count(), 15);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_reset_ends_every_session_and_does_not_sign_in(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    let token = client.recovery_token().await;
    let stored: String = sqlx::query_scalar("SELECT r::text FROM auth.recovery_links r")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!stored.contains(&token));

    let weak = client.reset(&token, "fraca").await;
    assert_eq!(weak.status, 422);
    assert_eq!(weak.body["error"]["field"], "password");
    assert!(client.is_signed_in(&session).await);
    let reset = client.reset(&token, NEW).await;

    assert_eq!(reset.status, 204);
    assert!(reset.cookies.starts_with("__Host-known_browser="));
    assert!(!client.is_signed_in(&reset.cookies).await);
    assert!(!client.is_signed_in(&session).await);
    assert_eq!(client.sign_in(OLD).await.status, 401);
    assert_eq!(client.sign_in(NEW).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn whoever_resets_the_password_signs_in_despite_the_failures_of_others(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let token = client.recovery_token().await;
    others_fail(&pool, "ana@example.com").await;
    let reset = client.reset(&token, NEW).await;
    let sign_in = async |cookies: &str| {
        let body = json!({ "email": "ana@example.com", "password": NEW });
        let reply = client.send("POST", "/sign-in", cookies, "same-origin", body);
        reply.await.status
    };

    assert_eq!(sign_in("").await, 429);
    assert_eq!(sign_in(&reset.cookies).await, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn expired_used_unused_and_invalid_links_return_one_single_error(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let used = client.recovery_token().await;
    let unused = client.recovery_token().await;
    assert_eq!(client.reset(&used, NEW).await.status, 204);
    let mut replies = vec![client.reset(&unused, "terceirasenha3#").await];
    let expired = client.recovery_token().await;
    sqlx::query("UPDATE auth.recovery_links SET expires_at = expires_at - interval '90 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    for token in [used.as_str(), expired.as_str(), "desconhecido", ""] {
        replies.push(client.reset(token, "terceirasenha3#").await);
    }

    assert_eq!(replies[0].status, 404);
    for reply in &replies {
        assert_eq!(*reply, replies[0]);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn one_link_is_never_used_twice_in_parallel(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let token = client.recovery_token().await;
    let mut attempts = JoinSet::new();
    for index in 0..20 {
        let (client, token) = (client.clone(), token.clone());
        attempts.spawn(async move {
            let password = format!("outrasenha{index}?");
            client.reset(&token, &password).await.status
        });
    }
    let statuses = attempts.join_all().await;

    assert_eq!(statuses.iter().filter(|status| **status == 204).count(), 1);
    assert_eq!(statuses.iter().filter(|status| **status == 404).count(), 19);
}

#[sqlx::test(migrations = "./migrations")]
async fn known_unknown_and_unverified_emails_get_the_same_answers_and_limit(pool: PgPool) {
    database(&pool).await;
    insert_unverified_user(&pool, "bia@example.com", "62900000002").await;
    let client = Client::new(&pool);
    client.emails.refuse(true);
    let mut per_email = Vec::new();
    for email in ["ana@example.com", "ninguem@example.com", "bia@example.com"] {
        let mut requests = JoinSet::new();
        for _ in 0..20 {
            let client = client.clone();
            requests.spawn(async move { client.request_recovery(email).await });
        }
        let replies = requests.join_all().await;
        let mut distinct: Vec<Reply> = Vec::new();
        let accepted = replies.iter().filter(|reply| reply.status == 204).count();
        assert_eq!(accepted, 3, "{email}");
        for reply in replies {
            if !distinct.contains(&reply) {
                distinct.push(reply);
            }
        }
        distinct.sort_by_key(|reply| reply.status);
        per_email.push(distinct);
    }

    assert_eq!(per_email[0].len(), 2);
    assert_eq!(per_email[0][1].body["error"]["code"], "rate_limited");
    assert!(per_email.iter().all(|replies| *replies == per_email[0]));
    let invalid = client.request_recovery("ana").await;
    assert_eq!(invalid.status, 422);
    assert_eq!(invalid.body["error"]["field"], "email");
}

#[sqlx::test(migrations = "./migrations")]
async fn writes_need_the_same_origin_and_changing_needs_a_session(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    let token = client.recovery_token().await;
    let body = json!({
        "email": "ana@example.com", "token": token, "current_password": OLD, "password": NEW,
    });

    for (method, uri) in [
        ("PUT", "/password"),
        ("POST", "/password-recoveries"),
        ("POST", "/password-resets"),
    ] {
        let refused = client.send(method, uri, &session, "cross-site", body.clone());
        assert_eq!(refused.await.status, 403, "{uri}");
    }

    assert_eq!(client.change("", OLD, NEW).await.status, 401);
    assert_eq!(client.sign_in(OLD).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn changes_enter_the_record_of_the_person_and_no_account(pool: PgPool) {
    let ana = database(&pool).await;
    let workspace = insert_workspace(&pool, "52998224725").await;
    insert_member(&pool, workspace, ana, Role::Owner).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    client.change(&session, "errada1!errada", NEW).await;
    client.change(&session, OLD, NEW).await;
    let token = client.recovery_token().await;
    client.reset(&token, "terceirasenha3#").await;

    assert_eq!(
        person_events(&pool, ana).await,
        ["session_started", "password_changed", "password_recovered"]
    );
    let published: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(published, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_changes_with_the_same_current_password_at_once_apply_only_one(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;

    let candidates = ["primeiranova1!", "segundanova2!"];
    let mut changes = JoinSet::new();
    for new in candidates {
        let (client, session) = (client.clone(), session.clone());
        changes.spawn(async move { (new, client.change(&session, OLD, new).await) });
    }
    let replies = changes.join_all().await;

    let winners: Vec<&str> = replies
        .iter()
        .filter(|(_, reply)| reply.status == 204)
        .map(|(new, _)| *new)
        .collect();
    assert_eq!(winners.len(), 1, "{replies:?}");
    for (_, reply) in replies.iter().filter(|(_, reply)| reply.status != 204) {
        assert_eq!(reply.status, 422);
        assert_eq!(reply.body["error"]["field"], "current_password");
    }
    assert_eq!(client.sign_in(winners[0]).await.status, 200);
    let loser = candidates.iter().find(|new| **new != winners[0]).unwrap();
    assert_eq!(client.sign_in(loser).await.status, 401);
}

#[sqlx::test(migrations = "./migrations")]
async fn change_and_reset_apply_the_shared_password_rule_cases(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    let token = client.recovery_token().await;

    for weak in ["senhalonga1", "sénhalonga1", "senha longa 1"] {
        let changed = client.change(&session, OLD, weak).await;
        assert_eq!(
            (changed.status, changed.body["error"]["field"].as_str()),
            (422, Some("password")),
            "{weak}"
        );
        let reset = client.reset(&token, weak).await;
        assert_eq!(
            (reset.status, reset.body["error"]["field"].as_str()),
            (422, Some("password")),
            "{weak}"
        );
    }
    assert_eq!(client.sign_in(OLD).await.status, 200);

    assert_eq!(client.reset(&token, NEW).await.status, 204);
    assert_eq!(client.sign_in(NEW).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_applied_change_or_reset_sends_a_notice_without_the_password(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    let last = "terceirasenha3#";

    client.change(&session, "errada1!errada", NEW).await;
    client.change(&session, OLD, "fraca").await;
    client.reset("desconhecido", NEW).await;
    assert_eq!(client.change(&session, OLD, NEW).await.status, 204);
    assert_eq!(client.notices(1).await.len(), 1);
    let token = client.recovery_token().await;
    assert_eq!(client.reset(&token, last).await.status, 204);

    let notices = client.notices(2).await;
    assert_eq!(notices.len(), 2);
    assert_ne!(notices[0].id, notices[1].id);
    for notice in notices {
        assert_eq!(notice.to, "ana@example.com");
        assert!(
            [OLD, NEW, last, &token]
                .iter()
                .all(|secret| !notice.text.contains(secret))
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_refused_notice_does_not_undo_the_change(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    client.emails.refuse(true);
    assert_eq!(client.change(&session, OLD, NEW).await.status, 204);
    assert_eq!(client.sign_in(NEW).await.status, 200);

    client.emails.refuse(false);
    let token = client.recovery_token().await;
    client.emails.refuse(true);
    assert_eq!(client.reset(&token, "terceirasenha3#").await.status, 204);
    assert_eq!(client.sign_in("terceirasenha3#").await.status, 200);
}

async fn hold_commits_while_locked(pool: &PgPool) {
    for sql in [
        "CREATE FUNCTION auth.wait_to_commit() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN PERFORM pg_advisory_xact_lock(1); RETURN NULL; END $$",
        "CREATE CONSTRAINT TRIGGER wait_to_commit AFTER UPDATE ON auth.users \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION auth.wait_to_commit()",
    ] {
        sqlx::query(sql).execute(pool).await.unwrap();
    }
}

async fn disconnect_during_commit(pool: &PgPool, request: impl Future<Output = Reply> + Send) {
    let mut lock = pool.acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock(1)")
        .execute(&mut *lock)
        .await
        .unwrap();
    let committing = async {
        loop {
            let found: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() \
                 AND wait_event = 'advisory' AND query ILIKE 'commit%')",
            )
            .fetch_one(&mut *lock)
            .await
            .unwrap();
            if found {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        reply = request => panic!("answered before the disconnection: {reply:?}"),
        () = committing => {}
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("the request did not reach its commit"),
    }
    sqlx::query("SELECT pg_advisory_unlock(1)")
        .execute(&mut *lock)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn a_client_that_disconnects_during_the_commit_still_causes_one_notice(pool: PgPool) {
    database(&pool).await;
    let client = Client::new(&pool);
    let session = client.sign_in(OLD).await.cookies;
    let last = "terceirasenha3#";
    hold_commits_while_locked(&pool).await;

    disconnect_during_commit(&pool, client.change(&session, OLD, NEW)).await;
    assert_eq!(client.notices(1).await.len(), 1);
    assert_eq!(client.sign_in(NEW).await.status, 200);

    let token = client.recovery_token().await;
    disconnect_during_commit(&pool, client.reset(&token, last)).await;
    assert_eq!(client.notices(2).await.len(), 2);
    assert_eq!(client.sign_in(last).await.status, 200);

    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(client.notices(2).await.len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_reset_does_not_turn_two_step_verification_off(pool: PgPool) {
    let ana = database(&pool).await;
    let client = Client::new(&pool);
    sqlx::query(
        "INSERT INTO auth.two_factors (id, user_id, encrypted_secret, created_at, enabled_at, last_used_step) \
         VALUES ($1, $2, 'x', now(), now(), 0)",
    )
    .bind(Uuid::now_v7())
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();
    let token = client.recovery_token().await;
    assert_eq!(client.reset(&token, NEW).await.status, 204);

    let reply = client.sign_in(NEW).await;

    assert_eq!(reply.body["data"]["status"], "second_step_required");
    assert!(!client.is_signed_in(&reply.cookies).await);
}

/// The minutes in which no link that already arrived works, when links are asked for all the time, as many as the
/// limits accept, and each e-mail takes `delay` minutes. The wait for the first e-mail does not count.
async fn minutes_without_a_link(pool: &PgPool, delay: usize) -> Vec<usize> {
    let client = Client::new(pool);
    let mut links: Vec<(usize, String)> = Vec::new();
    let mut without = Vec::new();
    for minute in 0..=200_usize {
        for sql in [
            "UPDATE auth.rate_limits SET hits = ARRAY(SELECT hit - interval '1 minute' FROM unnest(hits) AS hit ORDER BY hit)",
            "UPDATE auth.recovery_links SET created_at = created_at - interval '1 minute', \
             expires_at = expires_at - interval '1 minute'",
        ] {
            sqlx::query(sql).execute(pool).await.unwrap();
        }
        sqlx::query("DELETE FROM auth.rate_limits WHERE scope LIKE '%\\_per\\_ip'")
            .execute(pool)
            .await
            .unwrap();
        while client.request_recovery("ana@example.com").await.status == 204 {
            let sent = client.next_link(links.len()).await;
            links.push((minute + delay, sent));
        }
        let mut works = false;
        for (_, token) in links.iter().filter(|(arrives, _)| *arrives <= minute) {
            // A refused password does not use the link up.
            works |= client.reset(token, "fraca").await.status == 422;
        }
        if minute >= delay && !works {
            without.push(minute);
        }
    }
    assert_eq!(links.len(), 12, "3 an hour");
    without
}

#[sqlx::test(migrations = "./migrations")]
async fn a_link_that_arrived_works_until_the_next_one_arrives(pool: PgPool) {
    database(&pool).await;
    for delay in [0, 1, 29] {
        for sql in [
            "DELETE FROM auth.rate_limits",
            "DELETE FROM auth.recovery_links",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        let without = minutes_without_a_link(&pool, delay).await;
        assert_eq!(without, [0_usize; 0], "e-mails take {delay} minutes");
    }
}
