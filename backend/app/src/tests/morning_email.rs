//! What a person reads in the morning, and what never leaves with it.

use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use auth::{EMAIL_QUOTA_OVER, EmailGateway, EmailMessage};
use time::{Date, OffsetDateTime};

use super::customer_ownership::{agency, member_of, register};
use super::plain_logs::logs_of;
use super::properties::configured;
use super::*;
use crate::morning_agenda::AgendaOfCustomers;

const URI: &str = "/api/me/morning-email";

/// The first e-mail is of the day after the choice.
fn tomorrow() -> Date {
    clock::business_date(clock::now()) + time::Duration::DAY
}

fn at(utc_hour: u8) -> OffsetDateTime {
    tomorrow().with_hms(utc_hour, 0, 0).unwrap().assume_utc()
}

struct Morning {
    app: PgPool,
    router: Router,
    emails: Arc<InMemoryEmailGateway>,
    context: AuthContext,
}

impl Morning {
    async fn new(pool: &PgPool) -> Self {
        let app = app_role_pool(pool).await;
        let config = AuthConfig {
            visits_enabled: true,
            ..auth_config()
        };
        let emails = Arc::new(InMemoryEmailGateway::default());
        let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
        Self {
            router: configured(&app, config),
            context: auth_context(app.clone(), emails.clone(), whatsapp),
            emails,
            app,
        }
    }

    async fn turn_on(&self, session: &str) {
        let body = json!({ "enabled": true });
        let (status, answer) = call(&self.router, session, "PUT", URI, body).await;
        assert_eq!((status, &answer["data"]["enabled"]), (200, &json!(true)));
    }

    async fn agenda(&self, session: &str, member: Uuid, contact: Uuid, items: &[Item]) {
        for (due_on, due_time, is_visit) in items {
            let body = json!({
                "action": "Assunto reservado", "due_on": due_on.to_string(), "due_time": due_time,
                "assignee_id": member, "contact_id": contact,
                "visit": is_visit.then(|| json!({ "property_id": null, "note": "Nota reservada" })),
            });
            let uri = "/api/follow-ups";
            let (status, answer) = call(&self.router, session, "POST", uri, body).await;
            assert_eq!(status, 201, "{answer}");
        }
    }

    async fn run(&self, now: OffsetDateTime) {
        let agenda = Arc::new(AgendaOfCustomers(self.app.clone()));
        while auth::send_next_morning_email(&self.context, agenda.clone(), now)
            .await
            .unwrap()
        {}
    }
}

type Item = (Date, Option<&'static str>, bool);

#[derive(Default)]
struct NoQuota(AtomicUsize);

#[async_trait]
impl EmailGateway for NoQuota {
    async fn send(&self, _message: &EmailMessage) -> Result<(), UseCaseError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Err(UseCaseError::ExternalService(EMAIL_QUOTA_OVER.into()))
    }
}

/// Ana, with the choice on and a visit tomorrow.
async fn with_a_day(pool: &PgPool) -> Morning {
    let morning = Morning::new(pool).await;
    let ana = Person::ana(pool).await;
    let session = ana.sign_in(&morning.router).await;
    let contact = register(&morning.router, &session, "Eva Reservada", None).await;
    let member = member_of(pool, &ana).await;
    let items = [(tomorrow(), Some("16:00"), true)];
    morning.agenda(&session, member, contact, &items).await;
    morning.turn_on(&session).await;
    morning
}

fn sending_by(app: &PgPool, config: AuthConfig, emails: Arc<dyn EmailGateway>) -> AuthContext {
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let storage = Arc::new(InMemoryStorage::default());
    AuthContext::new(app.clone(), config, emails, whatsapp, storage)
}

#[sqlx::test(migrations = false)]
async fn nothing_goes_to_who_has_new_terms_to_accept(pool: PgPool) {
    let mut morning = with_a_day(&pool).await;
    let config = AuthConfig {
        terms: TermsSchedule::parse("1.0@2026-01-01").unwrap(),
        ..auth_config()
    };
    morning.context = sending_by(&morning.app, config, morning.emails.clone());

    morning.run(at(10)).await;

    assert!(morning.emails.sent().is_empty());
    // The same day with the terms in force goes out: only they held it back.
    sqlx::query("UPDATE auth.morning_emails SET done_at = NULL, next_attempt_at = $1")
        .bind(at(10))
        .execute(&pool)
        .await
        .unwrap();
    morning.context = sending_by(&morning.app, auth_config(), morning.emails.clone());
    morning.run(at(10)).await;
    assert_eq!(morning.emails.sent().len(), 1);
    morning.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_quota_that_is_over_ends_the_day_after_one_attempt(pool: PgPool) {
    let mut morning = with_a_day(&pool).await;
    let emails = Arc::new(NoQuota::default());
    morning.context = sending_by(&morning.app, auth_config(), emails.clone());

    let ((), logs) = logs_of(async {
        for hour in 10..15 {
            morning.run(at(hour)).await;
        }
    })
    .await;

    assert_eq!(emails.0.load(Ordering::Relaxed), 1);
    assert!(logs.contains("a morning e-mail was given up"), "{logs}");
    assert!(!logs.contains('@'), "{logs}");
    morning.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn one_email_says_how_many_and_when_in_each_account_and_names_nobody(pool: PgPool) {
    let morning = Morning::new(&pool).await;
    let router = &morning.router;
    let (agency_id, [_, bia, caio]) = agency(&pool).await;
    let bia_in_agency = member_of(&pool, &bia).await;
    let of_bia = bia.sign_in(router).await;
    let contact = register(router, &of_bia, "Eva Reservada", Some("me")).await;
    let (day, today) = (tomorrow(), clock::business_date(clock::now()));
    let items = [
        (day, None, false),
        (day, Some("09:05"), false),
        (day, Some("15:30"), true),
        (day, Some("10:00"), true),
        (today, Some("08:00"), false),
        (day + time::Duration::DAY, Some("11:00"), false),
    ];
    morning
        .agenda(&of_bia, bia_in_agency, contact, &items)
        .await;
    morning.turn_on(&of_bia).await;

    // Of somebody else, in the same agency.
    let of_caio = caio.sign_in(router).await;
    let contact = register(router, &of_caio, "Lia Reservada", Some("me")).await;
    let member = member_of(&pool, &caio).await;
    let items = [(day, Some("07:00"), false)];
    morning.agenda(&of_caio, member, contact, &items).await;

    let (email, phone) = ("dora@example.com", "+5562900000009");
    let dora = Person::insert(&pool, email, phone, "11144477735", "owner").await;
    sqlx::query("UPDATE auth.workspaces SET name = 'Conta Dois' WHERE id = $1")
        .bind(dora.workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    join_too(&pool, &bia, dora.workspace_id).await;
    let bia_with_dora: Uuid =
        sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1 AND workspace_id = $2")
            .bind(bia.user_id)
            .bind(dora.workspace_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let of_dora = dora.sign_in(router).await;
    let contact = register(router, &of_dora, "Davi Reservado", None).await;
    let items = [(day, None, false)];
    morning
        .agenda(&of_dora, bia_with_dora, contact, &items)
        .await;

    morning.run(at(9)).await;
    assert!(morning.emails.sent().is_empty(), "6h in Sao Paulo");
    let ((), logs) = logs_of(morning.run(at(10))).await;
    morning.run(at(11)).await;

    let sent = morning.emails.sent();
    assert_eq!(sent.len(), 1);
    let email = &sent[0];
    assert_eq!(email.to, bia.email);
    let expected = format!(
        "Conta Dois\n- 1 follow-up sem hora\n\
         Abrir a agenda: http://localhost:3000/agenda?conta={}\n\n\
         Imobiliária Inventada\n- 2 visitas: 10:00 e 15:30\n- 2 follow-ups: 09:05 e 1 sem hora\n\
         Abrir a agenda: http://localhost:3000/agenda?conta={agency_id}\n",
        dora.workspace_id
    );
    assert!(email.text.contains(&expected), "{}", email.text);
    for text in [&email.subject, &email.text, &logs] {
        for secret in ["eservad", "62987654321", "@"] {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
    }
    morning.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_mail_service_that_is_down_is_tried_again_until_noon(pool: PgPool) {
    let morning = Morning::new(&pool).await;
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&morning.router).await;
    let contact = register(&morning.router, &session, "Eva Reservada", None).await;
    let member = member_of(&pool, &ana).await;
    let items = [(tomorrow(), Some("16:00"), false)];
    morning.agenda(&session, member, contact, &items).await;
    morning.turn_on(&session).await;

    morning.emails.refuse(true);
    let ((), logs) = logs_of(morning.run(at(10))).await;
    assert!(
        logs.contains("a morning e-mail was not sent, will retry"),
        "{logs}"
    );
    for secret in [ana.email, "Inventada", "eservad"] {
        assert!(!logs.contains(secret), "{logs}");
    }
    morning.emails.refuse(false);
    morning.run(at(15)).await;
    assert!(morning.emails.sent().is_empty(), "12h in Sao Paulo");
    morning.run(at(14)).await;
    morning.run(at(14)).await;
    assert_eq!(morning.emails.sent().len(), 1);
    morning.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn nothing_goes_to_who_has_nothing_left_or_is_in_a_suspended_account(pool: PgPool) {
    let morning = Morning::new(&pool).await;
    let router = &morning.router;
    let (_, [ana, bia, _]) = agency(&pool).await;
    let (email, phone) = ("dora@example.com", "+5562900000009");
    let dora = Person::insert(&pool, email, phone, "11144477735", "owner").await;
    let items = [(tomorrow(), Some("16:00"), false)];
    for person in [&bia, &dora] {
        let session = person.sign_in(router).await;
        let own = (person.email == bia.email).then_some("me");
        let contact = register(router, &session, "Eva Reservada", own).await;
        let member = member_of(&pool, person).await;
        morning.agenda(&session, member, contact, &items).await;
        morning.turn_on(&session).await;
    }
    // The owner sees the customer of Bia, but it is not in her name.
    morning.turn_on(&ana.sign_in(router).await).await;
    for (sql, id) in [
        (
            "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1",
            bia.user_id,
        ),
        (
            "UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1",
            dora.workspace_id,
        ),
    ] {
        sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
    }

    morning.run(at(10)).await;

    assert!(morning.emails.sent().is_empty());
    let looked_at: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth.morning_emails WHERE done_at IS NOT NULL AND day = $1",
    )
    .bind(tomorrow())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(looked_at, 3);
    morning.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn with_the_switch_off_it_can_only_be_turned_off(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let on = configured(&app, auth_config());
    let session = ana.sign_in(&on).await;
    let (_, me) = get_as(&on, &session, "/api/me").await;
    assert_eq!(me["data"]["morning_email_enabled"], true);
    let (_, answer) = get_as(&on, &session, URI).await;
    assert_eq!(answer["data"]["enabled"], false, "off until somebody asks");
    let ask = |enabled| json!({ "enabled": enabled });
    assert_eq!(call(&on, &session, "PUT", URI, ask(true)).await.0, 200);

    let config = AuthConfig {
        morning_email_enabled: false,
        ..auth_config()
    };
    let off = configured(&app, config);
    let (_, me) = get_as(&off, &session, "/api/me").await;
    assert_eq!(me["data"].get("morning_email_enabled"), None);
    let (status, refused) = call(&off, &session, "PUT", URI, ask(true)).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("enabled"))
    );
    let (_, answer) = get_as(&off, &session, URI).await;
    assert_eq!(answer["data"]["enabled"], true, "the choice stays");
    assert_eq!(call(&off, &session, "PUT", URI, ask(false)).await.0, 200);
    let (_, answer) = get_as(&off, &session, URI).await;
    assert_eq!(answer["data"]["enabled"], false);

    let config = AuthConfig {
        terms: TermsSchedule::parse("1.0@2026-01-01").unwrap(),
        ..auth_config()
    };
    let outdated = configured(&app, config);
    let (_, me) = get_as(&outdated, &session, "/api/me").await;
    assert_eq!(me["data"]["pending_terms"]["outdated"], true);
    assert_eq!(me["data"].get("morning_email_enabled"), None);
    assert_eq!(get_as(&outdated, &session, URI).await.0, 403);
    app.close().await;
}
