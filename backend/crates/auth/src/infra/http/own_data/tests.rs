use std::io::{Cursor, Read};
use std::net::SocketAddr;

use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{InMemoryStorage, Storage, clock};
use sqlx::PgPool;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use tokio::task::JoinSet;
use tower::ServiceExt;
use uuid::Uuid;
use zip::ZipArchive;

use super::*;
use crate::application::gateways::InMemoryEmailGateway;
use crate::enterprise::value_objects::Role;
use crate::infra::crypto::AwsLcTotp;
use crate::infra::http::session::tests::{Browser, Reply};
use crate::infra::http::{protect, router as auth_router};
use crate::infra::jobs::notices;
use crate::test_support::{
    context, insert_member, insert_user, insert_workspace, person_events,
    showing_the_active_account,
};

const EMAIL: &str = "ana@example.com";
const PASSWORD: &str = "senhalonga1!";
const URI: &str = "/me/data-copy";
const LIMIT: &str =
    "Você já baixou os seus dados hoje o número máximo de vezes. Tente de novo amanhã.";

async fn copy(browser: &mut Browser, password: &str, code: &str) -> Reply {
    let body = json!({ "current_password": password, "code": code });
    browser.write("POST", URI, Some(body)).await
}

fn error(reply: &Reply) -> (u16, &str, &str, Option<&str>) {
    let error = &reply.body["error"];
    (
        reply.status,
        error["code"].as_str().unwrap_or_default(),
        error["message"].as_str().unwrap_or_default(),
        error["field"].as_str(),
    )
}

fn opened(reply: &Reply) -> Vec<(String, Vec<u8>)> {
    assert_eq!(reply.status, 200, "{}", reply.body);
    let mut archive = ZipArchive::new(Cursor::new(&reply.bytes)).unwrap();
    (0..archive.len())
        .map(|index| {
            let mut file = archive.by_index(index).unwrap();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            (file.name().unwrap().to_string(), bytes)
        })
        .collect()
}

async fn person(pool: &PgPool) -> (Uuid, Browser) {
    shared_kernel::migrate(pool).await.unwrap();
    let ana = insert_user(pool, EMAIL, "62900000001").await;
    let mut browser = Browser::new(pool);
    assert_eq!(browser.sign_in(EMAIL, PASSWORD).await.status, 200);
    (ana, browser)
}

struct TwoSteps {
    secret: String,
    step: i64,
    recovery_codes: Vec<String>,
}

impl TwoSteps {
    async fn enable(browser: &mut Browser) -> Self {
        let body = json!({ "current_password": PASSWORD });
        let setup = browser.write("POST", "/two-factor", Some(body)).await.body;
        let secret = setup["data"]["secret"].as_str().unwrap().to_string();
        let step = clock::now().unix_timestamp() / 30;
        let body = json!({ "code": AwsLcTotp::code(&secret, step) });
        let confirmed = browser
            .write("POST", "/two-factor/confirm", Some(body))
            .await;
        assert_eq!(confirmed.status, 200);
        let codes = confirmed.body["data"]["recovery_codes"].clone();
        Self {
            secret,
            step,
            recovery_codes: serde_json::from_value(codes).unwrap(),
        }
    }

    fn next_code(&self) -> String {
        AwsLcTotp::code(&self.secret, self.step + 1)
    }
}

async fn happened(pool: &PgPool, user_id: Uuid, event: &str, ago: Duration) {
    sqlx::query(
        "INSERT INTO auth.person_events (id, user_id, event, channel, occurred_at) \
         VALUES ($1, $2, $3, 'web', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(event)
    .bind(clock::now() - ago)
    .execute(pool)
    .await
    .unwrap();
}

async fn on_hold(browser: &mut Browser) -> bool {
    let answer = browser.get(URI).await;
    assert_eq!(answer.status, 200);
    answer.body["data"]["available_at"].is_string()
}

async fn downloads(pool: &PgPool, user_id: Uuid) -> usize {
    let events = person_events(pool, user_id).await;
    events
        .iter()
        .filter(|event| *event == "data_downloaded")
        .count()
}

#[sqlx::test(migrations = "./migrations")]
async fn three_copies_go_out_in_a_day_and_the_fourth_is_refused_with_a_reason(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    assert_eq!(Browser::new(&pool).get(URI).await.status, 401);
    assert_eq!(
        copy(&mut Browser::new(&pool), PASSWORD, "").await.status,
        401
    );
    let wrong = copy(&mut browser, "errada1!errada", "").await;
    let refusal = (
        422,
        "validation_error",
        "Senha incorreta.",
        Some("current_password"),
    );
    assert_eq!(error(&wrong), refusal);

    let mut calls = JoinSet::new();
    for _ in 0..5 {
        let mut browser = browser.clone();
        calls.spawn(async move { copy(&mut browser, PASSWORD, "").await });
    }
    let mut made = 0;
    for reply in calls.join_all().await {
        match reply.status {
            200 => made += 1,
            _ if error(&reply).1 == "data_copy_busy" => {}
            _ => assert_eq!(error(&reply), (429, "data_copy_limit", LIMIT, None)),
        }
    }
    assert!((1..=3).contains(&made), "{made}");
    for _ in made..3 {
        assert_eq!(copy(&mut browser, PASSWORD, "").await.status, 200);
    }
    let fourth = copy(&mut browser, PASSWORD, "").await;
    assert_eq!(error(&fourth), (429, "data_copy_limit", LIMIT, None));
    assert!(fourth.retry_after);
    assert_eq!(downloads(&pool, ana).await, 3);
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let mut other = Browser::new(&pool);
    other.sign_in("bia@example.com", PASSWORD).await;
    assert_eq!(copy(&mut other, PASSWORD, "").await.status, 200);
    assert_eq!(downloads(&pool, bia).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_wrong_password_counts_as_a_failed_sign_in(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    for _ in 0..5 {
        assert_eq!(copy(&mut browser, "errada1!errada", "").await.status, 422);
    }

    let blocked = copy(&mut browser, PASSWORD, "").await;

    assert_eq!((blocked.status, error(&blocked).1), (429, "rate_limited"));
    let sign_in = Browser::new(&pool).sign_in(EMAIL, PASSWORD).await;
    assert_eq!(sign_in.status, 429);
    assert_eq!(downloads(&pool, ana).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn without_two_steps_a_recent_change_holds_the_copy_for_a_day(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    let free = json!({ "data": { "available_at": null } });
    assert_eq!(browser.get(URI).await.body, free);
    for event in ["password_changed", "profile_changed", "two_factor_disabled"] {
        happened(&pool, ana, event, Duration::HOUR).await;
    }
    for event in ["password_recovered", "email_changed", "phone_changed"] {
        happened(&pool, ana, event, Duration::hours(25)).await;
        assert_eq!(browser.get(URI).await.body, free, "{event}");
        happened(&pool, ana, event, Duration::hours(23)).await;

        let held = browser.get(URI).await.body;
        let available_at = held["data"]["available_at"].as_str().unwrap();
        let available_at = OffsetDateTime::parse(available_at, &Rfc3339).unwrap();
        let wait = available_at - clock::now();
        assert!(
            wait > Duration::minutes(59) && wait <= Duration::HOUR,
            "{event} {wait}"
        );
        for password in [PASSWORD, "errada1!errada"] {
            let refused = copy(&mut browser, password, "").await;
            let message = format!(
                "Disponível a partir de {}. Sua senha, e-mail ou celular mudou há pouco, e esperamos um dia para proteger os seus dados.",
                clock::written_business_time(available_at)
            );
            assert_eq!(
                error(&refused),
                (429, "data_copy_on_hold", message.as_str(), None)
            );
            assert!(refused.retry_after);
        }
        sqlx::query("DELETE FROM auth.person_events WHERE event = $1")
            .bind(event)
            .execute(&pool)
            .await
            .unwrap();
    }
    assert_eq!(downloads(&pool, ana).await, 0);
    assert_eq!(copy(&mut browser, PASSWORD, "").await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_steps_ask_for_the_code_once_and_never_say_what_was_wrong(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    let two_steps = TwoSteps::enable(&mut browser).await;
    for event in ["password_recovered", "email_changed", "phone_changed"] {
        happened(&pool, ana, event, Duration::ZERO).await;
    }
    assert!(!on_hold(&mut browser).await);

    let right = two_steps.next_code();
    for (password, code) in [
        ("errada1!errada", right.as_str()),
        (PASSWORD, "abc"),
        (PASSWORD, ""),
    ] {
        let refused = copy(&mut browser, password, code).await;
        let message = "Senha ou código incorretos.";
        assert_eq!(error(&refused), (422, "validation_error", message, None));
    }
    assert_eq!(copy(&mut browser, PASSWORD, &right).await.status, 200);
    assert_eq!(copy(&mut browser, PASSWORD, &right).await.status, 422);
    let recovery = &two_steps.recovery_codes[0];
    assert_eq!(copy(&mut browser, PASSWORD, recovery).await.status, 200);

    let events = person_events(&pool, ana).await;
    assert_eq!(
        events[events.len() - 3..],
        ["data_downloaded", "recovery_code_used", "data_downloaded"]
    );
    let left = browser.get("/two-factor").await.body;
    assert_eq!(left["data"]["recovery_codes_left"], 9);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_steps_turned_on_after_a_change_do_not_lift_the_wait(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    for event in ["password_recovered", "email_changed", "phone_changed"] {
        happened(&pool, ana, event, Duration::hours(23)).await;
        let two_steps = TwoSteps::enable(&mut browser).await;
        assert!(on_hold(&mut browser).await, "{event}");
        // A later change, now with two steps on, does not lift the wait of the earlier one.
        happened(&pool, ana, "phone_changed", Duration::ZERO).await;
        assert!(on_hold(&mut browser).await, "{event}");
        let refused = copy(&mut browser, PASSWORD, &two_steps.next_code()).await;
        assert_eq!(
            (refused.status, error(&refused).1),
            (429, "data_copy_on_hold")
        );

        sqlx::query(
            "UPDATE auth.person_events SET occurred_at = occurred_at - interval '2 hours' \
             WHERE occurred_at < now() - interval '22 hours'",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert!(!on_hold(&mut browser).await, "{event}");
        let allowed = copy(&mut browser, PASSWORD, &two_steps.next_code()).await;
        assert_eq!(allowed.status, 200, "{event}");
        for table in ["person_events", "two_factors"] {
            sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM auth.{table}")))
                .execute(&pool)
                .await
                .unwrap();
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn two_steps_turned_off_and_on_again_count_from_the_last_time(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    let two_steps = TwoSteps::enable(&mut browser).await;
    happened(&pool, ana, "password_recovered", Duration::ZERO).await;
    assert!(!on_hold(&mut browser).await);

    let body = json!({ "current_password": PASSWORD, "code": two_steps.recovery_codes[0] });
    let off = browser
        .write("POST", "/two-factor/disable", Some(body))
        .await;
    assert!(off.status < 300, "{}", off.status);
    assert!(on_hold(&mut browser).await);
    TwoSteps::enable(&mut browser).await;
    assert!(on_hold(&mut browser).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_codes_reach_the_limit_shared_with_the_sign_in(pool: PgPool) {
    let (_, mut browser) = person(&pool).await;
    let two_steps = TwoSteps::enable(&mut browser).await;
    for _ in 0..5 {
        assert_eq!(copy(&mut browser, PASSWORD, "abc").await.status, 422);
    }
    let blocked = copy(&mut browser, PASSWORD, &two_steps.next_code()).await;
    assert_eq!((blocked.status, error(&blocked).1), (429, "rate_limited"));
    let warned: i64 =
        sqlx::query_scalar("SELECT count(*) FROM auth.notices WHERE kind = 'second_step_blocked'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(warned, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_notice_also_goes_to_the_address_changed_in_the_last_seven_days(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    for (user, email, days) in [
        (ana, "recente@example.com", 6),
        (ana, "antigo@example.com", 8),
        (ana, "ANA@example.com", 1),
        (bia, "outra@example.com", 1),
    ] {
        sqlx::query("INSERT INTO auth.previous_emails VALUES ($1, $2, $3)")
            .bind(user)
            .bind(email)
            .bind(clock::now() - Duration::days(days))
            .execute(&pool)
            .await
            .unwrap();
    }
    assert_eq!(copy(&mut browser, PASSWORD, "").await.status, 200);

    let mut context = context(pool.clone());
    let emails = Arc::new(InMemoryEmailGateway::default());
    context.email_gateway = emails.clone();
    notices(&context).handle().await.unwrap();

    let mut sent = emails.sent();
    sent.sort_by(|one, other| one.to.cmp(&other.to));
    let recipients: Vec<&str> = sent.iter().map(|message| message.to.as_str()).collect();
    assert_eq!(recipients, [EMAIL, "recente@example.com"]);
    let new_password = "Se não foi você, troque a senha agora: ";
    let only_support = "Se não foi você, fale agora com o suporte do Imobflix";
    for (message, advice, other) in [
        (&sent[0], new_password, only_support),
        (&sent[1], only_support, new_password),
    ] {
        assert_eq!(message.subject, "Uma cópia dos seus dados foi baixada");
        assert!(message.text.contains(advice), "{}", message.text);
        assert!(!message.text.contains(other), "{}", message.text);
    }
    assert!(!sent[1].text.contains("/recuperar-senha"));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_address_changed_before_the_notice_goes_hears_from_the_support(pool: PgPool) {
    let (ana, mut browser) = person(&pool).await;
    assert_eq!(copy(&mut browser, PASSWORD, "").await.status, 200);
    sqlx::query("UPDATE auth.users SET email = $2, email_normalized = $2 WHERE id = $1")
        .bind(ana)
        .bind("nova@example.com")
        .execute(&pool)
        .await
        .unwrap();

    let mut context = context(pool.clone());
    let emails = Arc::new(InMemoryEmailGateway::default());
    context.email_gateway = emails.clone();
    notices(&context).handle().await.unwrap();

    let sent = emails.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, EMAIL);
    assert!(
        sent[0]
            .text
            .contains("fale agora com o suporte do Imobflix")
    );
    assert!(!sent[0].text.contains("/recuperar-senha"));
}

#[derive(Default)]
struct BrokenStorage(InMemoryStorage);

struct SilentStorage;

#[async_trait]
impl Storage for SilentStorage {
    async fn put(&self, _: Uuid, _: &str, _: Vec<u8>, _: &str) -> Result<(), UseCaseError> {
        std::future::pending().await
    }
    async fn read(&self, _: Uuid, _: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        std::future::pending().await
    }
    async fn presigned_get(
        &self,
        _: Uuid,
        _: &str,
        _: std::time::Duration,
    ) -> Result<String, UseCaseError> {
        std::future::pending().await
    }
    async fn delete(&self, _: Uuid, _: &str) -> Result<(), UseCaseError> {
        std::future::pending().await
    }
    async fn list(&self, _: Uuid, _: &str) -> Result<Vec<String>, UseCaseError> {
        std::future::pending().await
    }
}

#[async_trait]
impl Storage for BrokenStorage {
    async fn put(
        &self,
        id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        kind: &str,
    ) -> Result<(), UseCaseError> {
        self.0.put(id, key, bytes, kind).await
    }
    async fn read(&self, _: Uuid, _: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        Err(UseCaseError::ExternalService("storage is down".into()))
    }
    async fn presigned_get(
        &self,
        id: Uuid,
        key: &str,
        expires_in: std::time::Duration,
    ) -> Result<String, UseCaseError> {
        self.0.presigned_get(id, key, expires_in).await
    }
    async fn delete(&self, id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.0.delete(id, key).await
    }
    async fn list(&self, id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.0.list(id, folder).await
    }
}

fn with_storage(pool: &PgPool, browser: &Browser, storage: Arc<dyn Storage>) -> Browser {
    let mut context = context(pool.clone());
    context.storage = storage;
    let router = protect(auth_router(context.clone()), &context);
    Browser {
        router: showing_the_active_account(router),
        ..browser.clone()
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_images_go_inside_and_a_copy_that_fails_neither_counts_nor_spends_the_code(
    pool: PgPool,
) {
    let (ana, mut browser) = person(&pool).await;
    let workspace = insert_workspace(&pool, "52998224725").await;
    insert_member(&pool, workspace, ana, Role::Owner).await;
    let two_steps = TwoSteps::enable(&mut browser).await;
    sqlx::query(
        "INSERT INTO auth.broker_profiles (user_id, photo_workspace_id, photo_key, creci_card_workspace_id, creci_card_key, created_at, updated_at) \
         VALUES ($1, $2, 'profiles/a.png', $2, 'profiles/b.jpg', now(), now())",
    )
    .bind(ana)
    .bind(workspace)
    .execute(&pool)
    .await
    .unwrap();
    let mut broken = with_storage(&pool, &browser, Arc::new(BrokenStorage::default()));
    let code = two_steps.next_code();
    for _ in 0..6 {
        assert_eq!(copy(&mut broken, PASSWORD, &code).await.status, 502);
    }
    assert_eq!(downloads(&pool, ana).await, 0);

    let storage = Arc::new(InMemoryStorage::default());
    let put = storage.put(
        workspace,
        "profiles/a.png",
        b"a photo".to_vec(),
        "image/png",
    );
    put.await.unwrap();
    let mut browser = with_storage(&pool, &browser, storage.clone());
    let reply = copy(&mut browser, PASSWORD, &code).await;

    let files = opened(&reply);
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["meus-dados.html", "dados.json", "foto.png"]);
    assert_eq!(files[2].1, b"a photo");
    let json: Value = serde_json::from_slice(&files[1].1).unwrap();
    assert_eq!(json["profile"]["photo"], "foto.png");
    assert_eq!(json["profile"]["creci_card"], Value::Null);
    let page = String::from_utf8(files[0].1.clone()).unwrap();
    assert!(page.contains("<dt>Carteira do CRECI</dt><dd>Não encontrada</dd>"));

    let put = storage.put(
        workspace,
        "profiles/b.jpg",
        b"a card".to_vec(),
        "image/jpeg",
    );
    put.await.unwrap();
    let reply = copy(&mut browser, PASSWORD, &two_steps.recovery_codes[0]).await;
    let files = opened(&reply);
    let images: Vec<(&str, &[u8])> = files[2..]
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    assert_eq!(
        images,
        [
            ("foto.png", b"a photo".as_slice()),
            ("carteira-creci.jpg", b"a card".as_slice())
        ]
    );
    let json: Value = serde_json::from_slice(&files[1].1).unwrap();
    assert_eq!(json["profile"]["photo"], "foto.png");
    assert_eq!(json["profile"]["creci_card"], "carteira-creci.jpg");
}

const BUSY: &str = "Há muitos downloads agora. Tente de novo em alguns minutos.";
const BIG: usize = 1024 * 1024;

async fn people_with_a_photo(pool: &PgPool, count: u8) -> Vec<(Uuid, Browser)> {
    shared_kernel::migrate(pool).await.unwrap();
    let workspace = insert_workspace(pool, "52998224725").await;
    let storage = Arc::new(InMemoryStorage::default());
    let put = storage.put(workspace, "profiles/a.png", vec![7; BIG], "image/png");
    put.await.unwrap();
    let shared = with_storage(pool, &Browser::new(pool), storage);
    let mut people = Vec::new();
    for number in 0..count {
        let email = format!("pessoa{number}@example.com");
        let id = insert_user(pool, &email, &format!("6290000{number:04}")).await;
        sqlx::query(
            "INSERT INTO auth.broker_profiles (user_id, photo_workspace_id, photo_key, created_at, updated_at) \
             VALUES ($1, $2, 'profiles/a.png', now(), now())",
        )
        .bind(id)
        .bind(workspace)
        .execute(pool)
        .await
        .unwrap();
        let mut browser = shared.clone();
        browser.ip = [192, 0, 2, number + 1];
        assert_eq!(browser.sign_in(&email, PASSWORD).await.status, 200);
        people.push((id, browser));
    }
    people
}

async fn left_unread(browser: &Browser) -> Response {
    let cookies = browser.cookies.iter();
    let cookies: Vec<String> = cookies
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    let body = json!({ "current_password": PASSWORD, "code": "" }).to_string();
    let request = Request::post(URI)
        .header("sec-fetch-site", "same-origin")
        .header(header::COOKIE, cookies.join("; "))
        .header(header::CONTENT_TYPE, "application/json")
        .extension(ConnectInfo(SocketAddr::from((browser.ip, 4000))))
        .body(Body::from(body))
        .unwrap();
    let response = browser.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200);
    response
}

async fn copy_when_free(browser: &mut Browser) -> Reply {
    for _ in 0..100 {
        let reply = copy(browser, PASSWORD, "").await;
        if error(&reply).1 != "data_copy_busy" {
            return reply;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("no slot came back");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_ninth_copy_open_is_refused_and_does_not_count_in_the_day(pool: PgPool) {
    let mut people = people_with_a_photo(&pool, 9).await;
    let mut open = Vec::new();
    for (_, browser) in &people[..8] {
        open.push(left_unread(browser).await);
    }
    let (ninth, browser) = people.last_mut().unwrap();
    for _ in 0..4 {
        let refused = copy(browser, PASSWORD, "").await;
        assert_eq!(error(&refused), (429, "data_copy_busy", BUSY, None));
        assert!(refused.retry_after);
    }
    assert_eq!(downloads(&pool, *ninth).await, 0);
    let wrong = copy(browser, "errada1!errada", "").await;
    assert_eq!(wrong.status, 422);

    let whole = to_bytes(open.pop().unwrap().into_body(), usize::MAX).await;
    assert!(whole.unwrap().len() > BIG);
    for _ in 0..3 {
        assert_eq!(copy_when_free(browser).await.status, 200);
    }
    let fourth = copy(browser, PASSWORD, "").await;
    assert_eq!(error(&fourth).1, "data_copy_limit");

    let last = left_unread(&people[7].1).await;
    let full = copy(&mut people[7].1, PASSWORD, "").await;
    assert_eq!(error(&full).1, "data_copy_busy");
    drop(last);
    assert_eq!(copy_when_free(&mut people[7].1).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_has_one_copy_open_and_an_address_two(pool: PgPool) {
    let mut people = people_with_a_photo(&pool, 3).await;
    let first = left_unread(&people[0].1).await;
    let mut other_tab = people[0].1.clone();
    other_tab.ip = [192, 0, 2, 200];
    let refused = copy(&mut other_tab, PASSWORD, "").await;
    assert_eq!(error(&refused), (429, "data_copy_busy", BUSY, None));

    let address = people[0].1.ip;
    people[1].1.ip = address;
    people[2].1.ip = address;
    let _second = left_unread(&people[1].1).await;
    let refused = copy(&mut people[2].1, PASSWORD, "").await;
    assert_eq!(error(&refused), (429, "data_copy_busy", BUSY, None));

    drop(first);
    assert_eq!(copy_when_free(&mut people[2].1).await.status, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn images_that_do_not_come_in_time_give_the_slot_back_and_do_not_count(pool: PgPool) {
    let (ana, browser) = people_with_a_photo(&pool, 1).await.remove(0);
    let mut context = context(pool.clone());
    assert_eq!(
        context.config.limits.data_copy_images_within,
        Duration::seconds(45)
    );
    context.config.limits.data_copy_images_within = Duration::milliseconds(200);
    context.storage = Arc::new(SilentStorage);
    let router = protect(auth_router(context.clone()), &context);
    let mut silent = Browser {
        router: showing_the_active_account(router),
        ..browser
    };
    for _ in 0..4 {
        let failed = copy(&mut silent, PASSWORD, "").await;
        assert_eq!(
            (failed.status, error(&failed).1),
            (502, "external_service_error")
        );
    }
    assert_eq!(downloads(&pool, ana).await, 0);
    assert!(context.copy_slots.take(ana, "ip").is_ok());
}
