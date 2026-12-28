use std::io;
use std::sync::LazyLock;

use ::catalogue::{CatalogueSwitches, Creci};
use ::sites::{SiteAccounts, SiteSwitches};
use shared_kernel::{AUDIT_RECORDED, PROPERTY_CAPTOR_TOLD};
use tracing::Dispatch;
use tracing::instrument::WithSubscriber;
use tracing::subscriber::NoSubscriber;
use tracing_subscriber::fmt::format::FmtSpan;

use super::*;
use crate::{panics, settings};

/// With only one subscriber, `tracing` remembers for all threads what the first of them wanted.
static SECOND_DISPATCH: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::new()));

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What production writes, and one line more at the end of each request.
pub(super) async fn logs_of<T>(work: impl Future<Output = T>) -> (T, String) {
    LazyLock::force(&SECOND_DISPATCH);
    let buffer = LogBuffer::default();
    let writer = buffer.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_span_events(FmtSpan::CLOSE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let output = work.with_subscriber(subscriber).await;
    let logs = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    (output, logs)
}

/// With the database closed, whatever reaches it fails and is logged.
#[sqlx::test(migrations = false)]
async fn a_line_of_a_request_has_its_route_and_nothing_that_was_sent(pool: PgPool) {
    let router = bare_router(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    pool.close().await;
    // The key of a form, the link of an invitation or of a recovery, a code, a password.
    let secret = Uuid::now_v7().to_string();
    let body = json!({
        "token": format!("{secret}.{secret}"), "code": secret, "password": secret,
        "email": format!("{secret}@example.com"), "name": secret,
    });
    let ask = async |method: &str, path: &str| {
        let request = Request::builder()
            .method(method)
            .uri(format!("{path}?search={secret}&token={secret}"))
            .header("content-type", "application/json")
            .header("sec-fetch-site", "same-origin")
            .header("origin", format!("https://{secret}.example.com"))
            .header("cookie", format!("session={secret}; invitation={secret}"))
            .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
            .body(Body::from(body.to_string()))
            .unwrap();
        let (answer, logs) = logs_of(router.clone().oneshot(request)).await;
        assert!(!logs.contains(&secret), "{method} {path}: {logs}");
        (answer.unwrap().status(), logs)
    };

    let api = serde_json::to_value(http::ApiDoc::openapi()).unwrap();
    for (path, methods) in api["paths"].as_object().unwrap() {
        let sent: String = path
            .split('/')
            .skip(1)
            .map(|part| match part.starts_with('{') {
                true => format!("/{secret}"),
                false => format!("/{part}"),
            })
            .collect();
        for method in methods.as_object().unwrap().keys() {
            let (status, logs) = ask(&method.to_uppercase(), &sent).await;
            // A route of a key that is off is documented and does not exist.
            let is_off = status == StatusCode::NOT_FOUND && logs.contains(r#"route="unknown""#);
            let route = format!("route=\"{path}\"");
            assert!(is_off || logs.contains(&route), "{method} {path}: {logs}");
        }
    }

    for (path, route) in [
        (
            format!("/api/public/lead-forms/{secret}/leads"),
            "/api/public/lead-forms/{key}/leads",
        ),
        ("/api/password-resets".into(), "/api/password-resets"),
    ] {
        let (status, logs) = ask("POST", &path).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}: {logs}");
        let failed = logs.lines().find(|line| line.contains("request failed"));
        let failed = failed.unwrap_or_default();
        assert!(failed.contains("method=POST"), "{logs}");
        assert!(failed.contains(&format!("route=\"{route}\"")), "{logs}");
    }
    for path in [format!("/{secret}"), format!("/api/{secret}/{secret}")] {
        let (_, logs) = ask("GET", &path).await;
        assert!(logs.contains(r#"route="unknown""#), "{logs}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_event_that_fails_says_why_and_nothing_of_what_it_carries(pool: PgPool) {
    const PERSON: &str = "Lia Inventada, lia@example.com";
    migrate(&pool).await.unwrap();
    // A text where each consumer expects an id: the reader of the JSON would repeat it.
    let payload = json!({
        "actor_id": PERSON, "deal_id": PERSON, "closing_id": PERSON, "member_id": PERSON,
        "property_id": PERSON, "record_id": PERSON, "rental_id": PERSON, "kind": PERSON, "name": PERSON,
    });
    let types = [
        AUDIT_RECORDED,
        DEAL_CLOSED,
        DEAL_REOPENED,
        PROPERTY_CAPTOR_TOLD,
        RENTAL_FEE_CHANGED,
        RENTAL_FEE_RECORDED,
    ];
    let mut conn = pool.acquire().await.unwrap();
    for event_type in types {
        let event = OutboxEvent::new(Uuid::now_v7(), event_type, payload.clone());
        outbox::publish(&mut conn, &event).await.unwrap();
    }
    drop(conn);
    let consumers = dispatcher::Consumers::new(&pool);

    let mut logs = String::new();
    for _ in 0..outbox::MAX_ATTEMPTS {
        sqlx::query("UPDATE kernel.outbox SET next_attempt_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        let (delivered, more) = logs_of(dispatcher::dispatch_once(&pool, &consumers)).await;
        assert_eq!(delivered.unwrap(), 0);
        logs += &more;
    }

    for line in ["outbox delivery failed", "outbox event gave up"] {
        for event_type in types {
            let cause = format!("invalid {event_type} payload");
            let says = |text: &str| text.contains(line) && text.contains(&cause);
            assert!(logs.lines().any(says), "{line} {event_type}: {logs}");
        }
    }
    let kept: Vec<String> =
        sqlx::query_scalar("SELECT last_error FROM kernel.outbox WHERE last_error IS NOT NULL")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(kept.len(), types.len());
    for text in kept.iter().chain([&logs]) {
        assert!(!text.contains("Lia") && !text.contains("lia@"), "{text}");
    }
}

#[tokio::test]
async fn the_start_says_what_counts_and_nothing_secret() {
    let line = async |auth: AuthConfig, departures, has_referrals, has_chat| {
        let sites = SiteSwitches {
            is_enabled: has_chat,
            accounts: SiteAccounts::Only([Uuid::now_v7()].into()),
            is_indexed: true,
        };
        let catalogue = CatalogueSwitches {
            is_enabled: true,
            accounts: [(Uuid::now_v7(), Creci::parse("GO-98765").unwrap())].into(),
            ..CatalogueSwitches::default()
        };
        let (_, logs) = logs_of(async {
            settings::log(
                &auth,
                departures,
                has_referrals,
                None,
                &roomy(),
                has_chat,
                has_chat,
                &sites,
                &catalogue,
                &settings::Server::default(),
            )
        })
        .await;
        logs
    };
    let secret = Uuid::now_v7().simple().to_string();
    let key = secret.repeat(2);
    let config = || AuthConfig {
        keys: AuthKeys::from_hex(&key, &key).unwrap(),
        access_token_keys: AccessTokenKeys::from_hex(&key, None).unwrap(),
        evolution_webhook_key: Some(secret.clone()),
        web_url: format!("https://{secret}.example.com"),
        support_email: Email::parse(&format!("{secret}@example.com")).ok(),
        phone_code_budget: PhoneCodeBudget {
            alert_email: Email::parse(&format!("{secret}@example.com")).ok(),
            ..PhoneCodeBudget::default()
        },
        ..auth_config()
    };

    // The three that need the properties are turned on, and do not count without them.
    let without_properties = AuthConfig {
        sign_up_open: false,
        terms: TermsSchedule::parse("1.0@2027-01-15").unwrap(),
        properties_enabled: false,
        contract_templates_enabled: false,
        agency_properties_enabled: true,
        visits_enabled: false,
        account_balances_enabled: false,
        morning_email_enabled: false,
        account_export_enabled: false,
        undo_import_enabled: false,
        auto_charges_enabled: false,
        creci_review: None,
        ..config()
    };
    let off = line(
        without_properties,
        DepartureSwitches::default(),
        true,
        false,
    )
    .await;
    let inviters = async |count: usize, sign_up_open| {
        let auth = AuthConfig {
            sign_up_open,
            own_account_inviters: (0..count).map(|_| Uuid::now_v7()).collect(),
            ..config()
        };
        let ids = auth.own_account_inviters.clone();
        let logs = line(auth, DepartureSwitches::default(), true, false).await;
        assert!(ids.iter().all(|id| !logs.contains(&id.to_string())));
        logs
    };
    let everybody = r#"own_account_inviters="all individual accounts""#;
    for (count, sign_up_open, said) in [
        (0, false, everybody),
        (1, false, r#"own_account_inviters="1""#),
        (2, false, r#"own_account_inviters="2""#),
        (1, true, everybody),
    ] {
        let logs = inviters(count, sign_up_open).await;
        assert!(logs.contains(said), "{said}: {logs}");
        let not_set = "OWN_ACCOUNT_INVITERS is not set: every individual account may invite";
        assert_eq!(logs.contains(not_set), count == 0, "{logs}");
    }
    let packages = DepartureSwitches {
        packages: true,
        ..DepartureSwitches::default()
    };
    let with_both = AuthConfig {
        proposals_enabled: true,
        contract_extra_fields_enabled: true,
        proposals_on_home_enabled: true,
        rent_funnel_enabled: true,
        authorization_fee_hint_enabled: true,
        ..config()
    };
    let on = line(with_both, packages, false, true).await;
    for (logs, parts) in [
        (
            &off,
            [
                r#"sign_up="closed""#,
                "terms=1.0@2027-01-15",
                r#" properties="off""#,
                r#"developments="off""#,
                r#"development_units="off""#,
                r#"rental_months="off""#,
                r#"ad_texts="off""#,
                r#"rental_fees="off""#,
                r#"transfer_shares="off""#,
                r#"agency_properties="off""#,
                r#"contract_templates="off""#,
                r#"contract_extra_fields="off""#,
                r#"departure_packages="off""#,
                r#"referrals="on""#,
                r#" visits="off""#,
                r#"property_visits="off""#,
                r#"owner_search="off""#,
                r#"account_balances="off""#,
                r#"undo_import="off""#,
                r#"auto_charges="off""#,
                r#"property_match="off""#,
                r#"proposals="off""#,
                r#"rent_funnel="off""#,
                r#"proposals_on_home="off""#,
                r#"authorization_fee_hint="off""#,
                r#"morning_email="off""#,
                r#"account_export="off""#,
                "owner_notices_kept_days=all",
                r#"chat="off""#,
                r#"notices_to_devices="off""#,
                r#"broker_sites="off" broker_sites_accounts=1 broker_sites_indexed="off" creci_review="off""#,
                r#"catalogue="off" catalogue_accounts=1"#,
            ],
        ),
        (
            &on,
            [
                r#"sign_up="open""#,
                "terms=none",
                r#" properties="on""#,
                r#"developments="on""#,
                r#"development_units="on""#,
                r#"rental_months="on""#,
                r#"ad_texts="on""#,
                r#"rental_fees="on""#,
                r#"transfer_shares="on""#,
                r#"contract_templates="on""#,
                r#"contract_extra_fields="on""#,
                r#"departure_packages="on""#,
                r#"referrals="off""#,
                r#" visits="on""#,
                r#"property_visits="on""#,
                r#"owner_search="on""#,
                r#"account_balances="on""#,
                r#"undo_import="on""#,
                r#"auto_charges="on""#,
                r#"property_match="on""#,
                r#"proposals="on""#,
                r#"rent_funnel="on""#,
                r#"proposals_on_home="on""#,
                r#"authorization_fee_hint="on""#,
                r#"morning_email="on""#,
                r#"account_export="on""#,
                r#"chat="on""#,
                r#"notices_to_devices="on""#,
                "person_events_kept_days=all",
                r#"broker_sites="on" broker_sites_accounts=1 broker_sites_indexed="on""#,
                r#"catalogue="after its first round" catalogue_accounts=1"#,
                "owner_notices_kept_days=all",
            ],
        ),
    ] {
        assert_eq!(logs.matches("settings in force").count(), 1, "{logs}");
        for part in parts {
            assert!(logs.contains(part), "{part}: {logs}");
        }
        assert!(!logs.contains(&secret), "{logs}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_start_says_what_the_role_of_the_api_may_do_and_how_many_came(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    // The same two people in two limits, where each address has another hash.
    sqlx::query(
        "INSERT INTO auth.rate_limits (scope, subject_hash, hits) VALUES \
         ('failed_sign_ins_per_ip', 'hash-a', ARRAY[now()]), ('failed_sign_ins_per_ip', 'hash-b', ARRAY[now()]), \
         ('codes_per_ip', 'hash-c', ARRAY[now()]), ('codes_per_ip', 'hash-d', ARRAY[now()]), \
         ('failed_sign_ins_per_email_and_ip', 'hash-e', ARRAY[now()]), \
         ('failed_sign_ins_per_email_and_ip', 'hash-f', ARRAY[now()]), \
         ('failed_sign_ins_per_email_and_ip', 'hash-g', ARRAY[now()])",
    )
    .execute(&pool)
    .await
    .unwrap();
    // One ready; three who did not finish, each with something else missing; and two who were removed.
    for (name, email, phone, removed) in [
        ("lia", true, true, false),
        ("bia", true, false, false),
        ("ana", false, true, false),
        ("rui", false, false, false),
        ("davi", true, true, true),
        ("nina", false, false, true),
    ] {
        sqlx::query(
            "INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, created_at, updated_at, \
             email_verified_at, phone_verified_at, deleted_at) \
             SELECT $1, 'Inventada', $2, $2, '+55' || $2, 'hash-h', now(), now(), \
             CASE WHEN $3 THEN now() END, CASE WHEN $4 THEN now() END, CASE WHEN $5 THEN now() END",
        )
        .bind(Uuid::now_v7())
        .bind(format!("{name}@example.com"))
        .bind(email)
        .bind(phone)
        .bind(removed)
        .execute(&pool)
        .await
        .unwrap();
    }
    let line = async |pool: &PgPool| {
        let server = settings::Server::read(pool).await;
        let departures = DepartureSwitches::default();
        let (_, logs) = logs_of(async {
            settings::log(
                &auth_config(),
                departures,
                false,
                None,
                &roomy(),
                false,
                false,
                &SiteSwitches::default(),
                &CatalogueSwitches::default(),
                &server,
            )
        })
        .await;
        logs
    };

    let logs = line(&app).await;
    for part in [
        r#"database_role="imobflix_app""#,
        "database_role_is_superuser=false",
        "database_role_rewrites_audit=false",
        "database_log=",
        "visitor_addresses=2",
        "people_ready=1",
        "people_unfinished=3",
    ] {
        assert!(logs.contains(part), "{part}: {logs}");
    }
    for secret in ["hash-", "example.com", "Inventada", "+55"] {
        assert!(!logs.contains(secret), "{secret}: {logs}");
    }

    // Two of yesterday and one of now: the proxy may have broken in between.
    sqlx::query(
        "UPDATE auth.rate_limits SET hits = ARRAY[now() - interval '1 day'] \
         WHERE subject_hash IN ('hash-a', 'hash-c', 'hash-d')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let logs = line(&app).await;
    assert!(logs.contains("visitor_addresses=1"), "{logs}");

    let logs = line(&pool).await;
    for part in [
        "database_role_is_superuser=true",
        "database_role_rewrites_audit=true",
    ] {
        assert!(logs.contains(part), "{part}: {logs}");
    }

    app.close().await;
    let logs = line(&app).await;
    assert!(logs.contains("settings in force"), "{logs}");
    assert!(!logs.contains("visitor_addresses"), "{logs}");
}

/// What a request does here has the text of a person in its panic.
async fn falls() -> StatusCode {
    panic!("Lia Inventada, lia@example.com")
}

#[tokio::test]
async fn a_panic_says_its_place_and_its_route_and_never_its_message() {
    // The tests share the process: the hook of before still shows why another one failed.
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        panics::log_place(info);
        before(info);
    }));
    let router = Router::new()
        .route("/api/contacts/{id}", axum::routing::get(falls))
        .layer(middleware::from_fn(http::name_the_route));
    let request = Request::get("/api/contacts/lia@example.com?search=Lia")
        .body(Body::empty())
        .unwrap();
    let (fell, logs) =
        logs_of(async { tokio::spawn(router.oneshot(request).with_current_subscriber()).await })
            .await;

    assert!(fell.unwrap_err().is_panic());
    let line = logs.lines().find(|line| line.contains("the code panicked"));
    let line = line.unwrap_or_else(|| panic!("no line of the panic: {logs}"));
    for part in [
        "plain_logs.rs",
        "line=",
        r#"route="/api/contacts/{id}""#,
        "method=GET",
    ] {
        assert!(line.contains(part), "{part}: {line}");
    }
    assert!(!logs.contains("Lia") && !logs.contains("lia@"), "{logs}");
}
