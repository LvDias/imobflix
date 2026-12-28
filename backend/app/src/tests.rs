use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ::properties::{Disk, DiskSpace, PhotoSpace, SpaceAlert, SpaceWarning};
use auth::{
    AccessTokenKeys, AuthConfig, AuthContext, AuthKeys, AuthLimits, Email, InMemoryEmailGateway,
    InMemoryWhatsAppGateway, PhoneCodeBudget, RateLimit, TermsSchedule,
};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use axum::middleware::{self, Next};
use customers::{CustomersContext, DepartureSwitches, Member, MemberDirectory, SiteFormLimits};
use finance::{FinanceContext, FinanceMembers};
use serde_json::{Value, json};
use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, Channel, ClientIp, DEAL_CLOSED, DEAL_REOPENED,
    Encryption, InMemoryStorage, OutboxEvent, RENTAL_FEE_CHANGED, RENTAL_FEE_RECORDED,
    UseCaseError, WORKSPACE_CREATED, clock, outbox,
};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

use crate::assistant_chat::Chat;
use crate::bodies::BodyLimits;
use crate::charge_mailer::EmailChargeMailer;
use crate::deal_properties::PropertiesOfDeals;
use crate::finance_members::AuthFinanceMembers;
use crate::limits::AuthLimiter;
use crate::members::{AuthMemberDirectory, ManagersOfAccount};
use crate::owned_properties::PropertiesOfCustomers;
use crate::owner_notice_mailer::EmailOwnerNoticeMailer;
use crate::photo_cleaner::PhotosWithoutMetadata;
use crate::photo_space::{OperatorAlert, ServerDisk};
use crate::uploads::UploadLimits;
use crate::waiting_mailer::EmailWaitingMailer;
use crate::{dispatcher, grant_app_role, healthcheck, http, migrate};

mod account_balances;
mod account_closure;
mod account_export;
mod agency_deal_links;
mod agency_property_people;
mod assistant_chat;
mod assistant_conversations;
mod assistant_locks;
mod assistant_reading;
mod assistant_settings;
mod audit_words;
mod auto_charges;
mod bodies;
mod busy_tables;
mod captor_notices;
mod catalogue;
mod catalogue_operation;
mod catalogue_tables;
mod cited_files;
mod cleanup;
mod closing_owners;
mod commissions;
mod contract_templates;
mod creci_checks;
mod customer_labels;
mod customer_ownership;
mod customer_privacy;
mod customer_proposals;
mod customer_referrals;
mod customer_rent_funnel;
mod customer_visits;
mod dashboard_numbers;
mod deal_developments;
mod deal_properties;
mod deal_units;
mod followed_deals;
mod grants;
mod morning_email;
mod old_data;
mod own_data;
mod person_dashboards;
mod person_record;
mod photo_space;
mod plain_logs;
mod platform_team;
mod platform_team_script;
mod properties;
mod property_authorizations;
mod property_files;
mod property_match;
mod property_owners;
mod property_referrals;
mod property_rental_months;
mod property_rentals;
mod property_side_requests;
mod push_devices;
mod rental_fees;
mod rental_money;
mod restore;
mod restore_owners;
mod site_forms;
mod site_ports;
mod sites;
mod stuck_queue;
mod suspended_accounts;
mod terms;
mod transfer_shares;
mod undo_import;
mod uploads;

const PASSWORD: &str = "senhalonga1!";
const SHOWN_WORKSPACE: &str = "x-workspace-id";
const PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$2qnWCHQLyePbFpJNrTiI0A$8chqhZaeeGrhBw7WF6B8bQ0Fw8BFTEP4Jq5/9YAtFGE";

#[derive(Clone, Copy)]
struct Person {
    email: &'static str,
    user_id: Uuid,
    workspace_id: Uuid,
}

impl Person {
    async fn ana(pool: &PgPool) -> Self {
        Self::insert(
            pool,
            "ana@example.com",
            "+5562900000001",
            "52998224725",
            "owner",
        )
        .await
    }

    async fn bia(pool: &PgPool, role: &str) -> Self {
        Self::insert(
            pool,
            "bia@example.com",
            "+5562900000002",
            "11144477735",
            role,
        )
        .await
    }

    async fn insert(
        pool: &PgPool,
        email: &'static str,
        phone: &str,
        document: &str,
        role: &str,
    ) -> Self {
        let [user_id, workspace_id] = [Uuid::now_v7(), Uuid::now_v7()];
        sqlx::query(
            "INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, email_verified_at, phone_verified_at, created_at, updated_at) \
             VALUES ($1, 'Pessoa Inventada', $2, $2, $3, $4, now(), now(), now(), now())",
        )
        .bind(user_id)
        .bind(email)
        .bind(phone)
        .bind(PASSWORD_HASH)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at) \
             VALUES ($1, 'Imobiliária Inventada', 'cpf', $2, now(), now())",
        )
        .bind(workspace_id)
        .bind(document)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(user_id)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
        Self {
            email,
            user_id,
            workspace_id,
        }
    }

    async fn sign_in(&self, router: &Router) -> String {
        let body = json!({ "email": self.email, "password": PASSWORD });
        send(router, "POST", "/api/sign-in", "", body).await.0
    }
}

/// The body of a change made from a screen that shows a broker, or an admin who goes back to broker.
fn new_role(role: &str) -> Value {
    let shown = if role == "broker" { "admin" } else { "broker" };
    json!({ "role": role, "shown": { "role": shown, "finance_granted": false } })
}

fn router(pool: PgPool) -> Router {
    router_with(
        pool,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    )
}

fn router_with(
    pool: PgPool,
    email_gateway: Arc<InMemoryEmailGateway>,
    whatsapp_gateway: Arc<InMemoryWhatsAppGateway>,
) -> Router {
    showing_the_active_account(bare_router(pool, email_gateway, whatsapp_gateway))
}

fn showing_the_active_account(router: Router) -> Router {
    let api = router.clone();
    router.layer(middleware::from_fn(
        move |mut request: axum::extract::Request, next: Next| {
            let api = api.clone();
            async move {
                if !request.method().is_safe() && !request.headers().contains_key(SHOWN_WORKSPACE) {
                    let mut me = Request::get("/api/me").body(Body::empty()).unwrap();
                    if let Some(cookies) = request.headers().get(header::COOKIE) {
                        me.headers_mut().insert(header::COOKIE, cookies.clone());
                    }
                    let me = api.oneshot(me).await.unwrap().into_body();
                    let me = to_bytes(me, usize::MAX).await.unwrap();
                    let me: Value = serde_json::from_slice(&me).unwrap_or_default();
                    let me = &me["data"];
                    let pending = &me["pending_terms"]["active_workspace_id"];
                    if let Some(id) = me["workspace"]["id"].as_str().or(pending.as_str()) {
                        let id = id.parse().unwrap();
                        request.headers_mut().insert(SHOWN_WORKSPACE, id);
                    }
                }
                next.run(request).await
            }
        },
    ))
}

fn bare_router(
    pool: PgPool,
    email_gateway: Arc<InMemoryEmailGateway>,
    whatsapp_gateway: Arc<InMemoryWhatsAppGateway>,
) -> Router {
    limited_router(
        pool,
        email_gateway,
        whatsapp_gateway,
        UploadLimits::default(),
    )
}

fn limited_router(
    pool: PgPool,
    email_gateway: Arc<InMemoryEmailGateway>,
    whatsapp_gateway: Arc<InMemoryWhatsAppGateway>,
    upload_limits: UploadLimits,
) -> Router {
    let auth = auth_context(pool.clone(), email_gateway, whatsapp_gateway);
    router_with_limits(pool, auth, upload_limits, BodyLimits::default())
}

fn router_with_limits(
    pool: PgPool,
    auth: AuthContext,
    upload_limits: UploadLimits,
    body_limits: BodyLimits,
) -> Router {
    // A failing test prints the reason behind each 500, which the answer hides.
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::ERROR)
        .with_test_writer()
        .try_init();
    let customers = customers_context(&pool, &auth);
    http::router(
        pool.clone(),
        auth,
        customers,
        sites::configured(&pool, []),
        roomy(),
        upload_limits,
        body_limits,
    )
}

struct RoomyDisk;

impl Disk for RoomyDisk {
    fn space(&self) -> Result<DiskSpace, UseCaseError> {
        Ok(DiskSpace {
            total_bytes: 100_000_000_000,
            free_bytes: 50_000_000_000,
        })
    }
}

fn roomy() -> PhotoSpace {
    PhotoSpace {
        account_bytes: 1_000_000_000,
        total_bytes: 1_000_000_000,
        disk: Arc::new(RoomyDisk),
    }
}

fn customers_context(pool: &PgPool, auth: &AuthContext) -> CustomersContext {
    let properties = Arc::new(PropertiesOfDeals {
        pool: pool.clone(),
        is_enabled: auth.properties_enabled(),
        is_open_to_agencies: auth.agency_properties_enabled(),
        has_developments: auth.developments_enabled(),
        has_units: auth.development_units_enabled(),
    });
    let encryption = Encryption::from_hex(&"01".repeat(32)).unwrap();
    CustomersContext {
        property_directory: properties.clone(),
        property_lock: properties,
        pool: pool.clone(),
        properties: Arc::new(PropertiesOfCustomers {
            encryption: encryption.clone(),
            photo_space: Some(roomy()),
        }),
        encryption,
        members: Arc::new(AuthMemberDirectory::new(pool.clone())),
        managers: Arc::new(ManagersOfAccount),
        passwords: Arc::new(crate::passwords::AuthPasswords(auth.clone())),
        limits: Arc::new(AuthLimiter(auth.rate_limiter())),
        deal_stopped_after_days: 7,
        storage: Arc::new(InMemoryStorage::default()),
        site_form_limits: SiteFormLimits::default(),
        departures: DepartureSwitches::default(),
        referrals_enabled: true,
        visits_enabled: auth.visits_enabled(),
        property_visits_enabled: auth.property_visits_enabled(),
        property_match_enabled: auth.property_match_enabled(),
        proposals_enabled: auth.proposals_enabled(),
        rent_funnel_enabled: auth.rent_funnel_enabled(),
        owner_notice_retention: None,
    }
}

fn assistant_on() -> Option<Chat> {
    Some(Chat {
        config: assistant::AssistantConfig {
            workspaces: assistant::Workspaces::All,
            ceilings: assistant::Ceilings {
                everyone: 50_000_000,
                account: 5_000_000,
            },
        },
        model: assistant_chat::two_lines(false),
        improver: assistant_chat::two_lines(false),
        alert_email: None,
        stopping: tokio::sync::watch::channel(false).1,
    })
}

fn auth_config() -> AuthConfig {
    let key = "01".repeat(32);
    AuthConfig {
        keys: AuthKeys::from_hex(&key, &key).unwrap(),
        access_token_keys: AccessTokenKeys::from_hex(&key, None).unwrap(),
        limits: AuthLimits::default(),
        terms: TermsSchedule::default(),
        trusted_proxies: Vec::new(),
        evolution_webhook_key: None,
        phone_code_budget: PhoneCodeBudget::default(),
        web_url: "http://localhost:3000".into(),
        support_email: None,
        agency_creation_enabled: false,
        departures_enabled: false,
        sign_up_open: true,
        own_account_inviters: Vec::new(),
        properties_enabled: true,
        developments_enabled: true,
        development_units_enabled: true,
        rental_months_enabled: true,
        ad_texts_enabled: true,
        rental_fees_enabled: true,
        transfer_shares_enabled: true,
        agency_properties_enabled: false,
        contract_templates_enabled: true,
        contract_extra_fields_enabled: false,
        visits_enabled: true,
        property_visits_enabled: true,
        owner_search_enabled: true,
        account_balances_enabled: true,
        undo_import_enabled: true,
        auto_charges_enabled: true,
        property_match_enabled: true,
        proposals_enabled: false,
        rent_funnel_enabled: false,
        proposals_on_home_enabled: false,
        authorization_fee_hint_enabled: false,
        morning_email_enabled: true,
        account_export_enabled: true,
        person_event_retention: None,
        creci_review: Some(auth::CreciReviewAccounts::All),
    }
}

fn auth_context(
    pool: PgPool,
    email_gateway: Arc<InMemoryEmailGateway>,
    whatsapp_gateway: Arc<InMemoryWhatsAppGateway>,
) -> AuthContext {
    AuthContext::new(
        pool,
        auth_config(),
        email_gateway,
        whatsapp_gateway,
        Arc::new(InMemoryStorage::default()),
    )
    .with_manager_guard(Arc::new(ManagersOfAccount))
    .with_photo_cleaner(Arc::new(PhotosWithoutMetadata::default()))
}

async fn dispatch_all(pool: &PgPool) {
    let consumers = dispatcher::Consumers::new(pool);
    while dispatcher::dispatch_once(pool, &consumers).await.unwrap() > 0 {}
    let left: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('event_type', event_type, 'attempts', attempts, \
         'last_error', last_error, 'next_attempt_at', next_attempt_at, 'now', now()) \
         FROM kernel.outbox WHERE processed_at IS NULL ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(left.is_empty(), "events left in the outbox: {left:?}");
}

fn unreachable_pool() -> PgPool {
    PgPoolOptions::new()
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap()
}

async fn get(router: Router, uri: &str) -> (StatusCode, Value) {
    get_as(&router, "", uri).await
}

async fn get_as(router: &Router, cookies: &str, uri: &str) -> (StatusCode, Value) {
    let request = Request::get(uri).header(header::COOKIE, cookies);
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn audit_records_return_401_when_signed_out() {
    let (status, body) = get(router(unreachable_pool()), "/api/audit-records").await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthorized");
}

#[sqlx::test(migrations = false)]
async fn a_limit_out_of_range_returns_422_on_its_field(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let long_entity = format!("entity={}", "a".repeat(65));

    for (query, field) in [("per_page=101", "per_page"), (&long_entity, "entity")] {
        let uri = format!("/api/audit-records?{query}");
        let (status, body) = get_as(&router, &session, &uri).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["field"], field);
    }
}

#[sqlx::test(migrations = false)]
async fn malformed_query_returns_422_on_the_offending_field(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for (query, field) in [
        ("page=-1", json!("page")),
        ("per_page=abc", json!("per_page")),
        ("entity=property&entity_id=nope", json!("entity_id")),
        ("page=1&page=2", Value::Null),
    ] {
        let uri = format!("/api/audit-records?{query}");
        let (status, body) = get_as(&router, &session, &uri).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(
            body,
            json!({ "error": {
                "code": "validation_error",
                "message": "Parâmetros de consulta inválidos.",
                "field": field,
            } }),
            "{query}"
        );
    }
}

#[tokio::test]
async fn unknown_routes_and_wrong_methods_return_the_standard_error_body() {
    for (method, uri, status, code, message) in [
        ("GET", "/nope", 404, "not_found", "Registro não encontrado."),
        (
            "GET",
            "/api/nope",
            404,
            "not_found",
            "Registro não encontrado.",
        ),
        (
            "POST",
            "/api/audit-records",
            405,
            "method_not_allowed",
            "Operação não permitida neste endereço.",
        ),
        (
            "DELETE",
            "/api/health",
            405,
            "method_not_allowed",
            "Operação não permitida neste endereço.",
        ),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("sec-fetch-site", "same-origin")
            .body(Body::empty())
            .unwrap();
        let response = router(unreachable_pool()).oneshot(request).await.unwrap();

        assert_eq!(response.status().as_u16(), status, "{method} {uri}");
        if status == 405 {
            assert_eq!(response.headers()["allow"], "GET,HEAD", "{method} {uri}");
        }
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({ "error": { "code": code, "message": message, "field": null } }),
            "{method} {uri}"
        );
    }
}

const ROUTES_WITHOUT_AN_ACCOUNT: [&str; 23] = [
    // With a gate of its own. Its test is in `platform_team`.
    "/api/platform",
    "/api/me/requests-to-answer",
    "/api/departures",
    "/api/me/data-copy",
    "/api/me/push-device",
    "/api/me/morning-email",
    "/api/terms",
    "/api/me/terms-acceptances",
    "/api/me/terms-notices",
    "/api/health",
    "/api/me/security-events",
    "/api/me/rule-acceptances",
    "/api/sign-",
    "/api/sessions",
    "/api/active-workspace",
    "/api/workspaces",
    "/api/opened-invitation",
    "/api/marketing-consent",
    "/api/contact-changes",
    "/api/password",
    "/api/two-factor",
    "/api/public/lead-forms",
    "/api/public/site",
];

fn contract() -> Value {
    serde_json::to_value(http::ApiDoc::openapi()).unwrap()
}

async fn answers_of_every_account_route(
    router: &Router,
    session: &str,
    shown: Option<Uuid>,
) -> Vec<(String, u16, Value)> {
    let doc = contract();
    let mut answers = Vec::new();
    for (path, operations) in doc["paths"].as_object().unwrap() {
        if path == "/api/me"
            || ROUTES_WITHOUT_AN_ACCOUNT
                .iter()
                .any(|prefix| path.starts_with(prefix))
        {
            continue;
        }
        let uri = path
            .split('/')
            .map(|part| match part.starts_with('{') {
                true => Uuid::now_v7().to_string(),
                false => part.to_string(),
            })
            .collect::<Vec<_>>()
            .join("/");
        for method in operations.as_object().unwrap().keys() {
            let mut request = Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(&uri)
                .header(header::COOKIE, session)
                .header(header::CONTENT_TYPE, "application/json")
                .header("sec-fetch-site", "same-origin");
            if let Some(shown) = shown {
                request = request.header(SHOWN_WORKSPACE, shown.to_string());
            }
            let request = request.body(Body::from("{}")).unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            let status = response.status().as_u16();
            let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            answers.push((format!("{method} {path}"), status, body));
        }
    }
    assert!(answers.len() > 100, "{}", answers.len());
    answers
}

#[sqlx::test(migrations = false)]
async fn every_route_of_an_account_refuses_a_tab_that_shows_another(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;

    let another = Some(Uuid::now_v7());
    for (route, status, body) in answers_of_every_account_route(&router, &session, another).await {
        let answer = (status, &body["error"]["code"]);
        assert_eq!(answer, (409, &json!("workspace_changed")), "{route}");
    }
}

#[sqlx::test(migrations = false)]
async fn every_write_of_an_account_refuses_a_page_that_does_not_say_which_it_shows(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = bare_router(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let outdated = json!({ "error": {
        "code": "page_outdated",
        "message": "Atualize a página para continuar.",
        "field": null
    } });

    let mut writes = 0;
    for (route, status, body) in answers_of_every_account_route(&router, &session, None).await {
        if route.starts_with("get ") {
            assert_ne!(body, outdated, "{route}");
        } else {
            assert_eq!((status, &body), (422, &outdated), "{route}");
            writes += 1;
        }
    }
    assert!(writes > 60, "{writes}");
}

#[sqlx::test(migrations = false)]
async fn every_route_of_an_account_asks_who_has_several_and_chose_none(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &ana, bia.workspace_id).await;
    let session = ana.sign_in(&router).await;

    for (route, status, body) in answers_of_every_account_route(&router, &session, None).await {
        let answer = (status, &body["error"]["code"]);
        assert_eq!(
            answer,
            (403, &json!("workspace_choice_required")),
            "{route}"
        );
    }
}

async fn join_too(pool: &PgPool, person: &Person, workspace_id: Uuid) {
    sqlx::query(
        "INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at) \
         VALUES ($1, $2, $3, 'admin', now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(person.user_id)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_charge_email_of_each_account_names_and_links_only_that_account(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &ana, bia.workspace_id).await;
    sqlx::query("UPDATE auth.workspaces SET name = 'Conta da Bia' WHERE id = $1")
        .bind(bia.workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    let emails = Arc::new(InMemoryEmailGateway::default());
    let mailer = EmailChargeMailer {
        pool: pool.clone(),
        email_gateway: emails.clone(),
        web_url: "https://imobflix.example".into(),
    };

    for workspace_id in [ana.workspace_id, bia.workspace_id] {
        let email = finance::ChargeNoticeEmail {
            id: Uuid::now_v7(),
            workspace_id,
            user_id: ana.user_id,
            charges: Vec::new(),
        };
        finance::ChargeMailer::send(&mailer, &email).await.unwrap();
    }

    let accounts = [
        ("Imobiliária Inventada", ana.workspace_id),
        ("Conta da Bia", bia.workspace_id),
    ];
    let sent = emails.sent();
    assert_eq!(sent.len(), 2);
    for (index, email) in sent.iter().enumerate() {
        assert_eq!(email.to, ana.email);
        for (other, (name, id)) in accounts.iter().enumerate() {
            let link = format!("/financeiro/avisos?conta={id}\n");
            assert_eq!(
                email.text.contains(&format!("na conta {name}. ")),
                index == other
            );
            assert_eq!(email.text.contains(&link), index == other);
        }
    }

    sqlx::query("UPDATE auth.users SET deleted_at = now() WHERE id = $1")
        .bind(ana.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let email = finance::ChargeNoticeEmail {
        id: Uuid::now_v7(),
        workspace_id: bia.workspace_id,
        user_id: ana.user_id,
        charges: Vec::new(),
    };
    let refused = finance::ChargeMailer::send(&mailer, &email).await;
    assert!(matches!(refused, Err(UseCaseError::NotFound(_))));
    assert_eq!(emails.sent().len(), 2);
}

#[test]
fn openapi_documents_every_route() {
    let doc = serde_json::to_value(http::ApiDoc::openapi()).unwrap();
    for path in [
        "/api/health",
        "/api/audit-records",
        "/api/audit-records/{id}",
        "/api/subscription",
        "/api/sign-in",
        "/api/sign-out",
        "/api/me",
        "/api/me/morning-email",
        "/api/account-export",
        "/api/account-export/download",
        "/api/active-workspace",
        "/api/sessions",
        "/api/sessions/refresh",
        "/api/sessions/{id}",
        "/api/sign-ups",
        "/api/sign-ups/current",
        "/api/sign-ups/current/phone",
        "/api/sign-ups/current/{channel}/codes",
        "/api/sign-ups/current/{channel}/confirm",
        "/api/marketing-consent",
        "/api/profile",
        "/api/profile/photo",
        "/api/profile/creci-check-requests",
        "/api/platform/entry",
        "/api/platform/entries",
        "/api/platform/creci-checks",
        "/api/platform/creci-checks/{user_id}/card-views",
        "/api/stages",
        "/api/contacts",
        "/api/contacts/searches",
        "/api/contacts/matches",
        "/api/contacts/birthdays",
        "/api/contacts/removed",
        "/api/contacts/{id}",
        "/api/contacts/{id}/reveals",
        "/api/stages/{id}",
        "/api/stages/order",
        "/api/deals",
        "/api/deals/board",
        "/api/deals/{id}",
        "/api/deals/{id}/place",
        "/api/deals/{id}/close",
        "/api/deals/{id}/lose",
        "/api/deals/{id}/release",
        "/api/departures",
        "/api/departures/{id}",
        "/api/departures/{id}/deals/{deal_id}/commission-answer",
        "/api/departures/{id}/deals/{deal_id}/contest",
        "/api/departures/{id}/requests",
        "/api/me/requests-to-answer",
        "/api/departures/{id}/customers/search",
        "/api/departures/{id}/customers/{contact_id}/requests",
        "/api/broker-requests",
        "/api/broker-requests/{id}/answer",
        "/api/departures/{id}/requests/{request_id}/answer",
        "/api/member-departures",
        "/api/member-departures/search",
        "/api/member-departures/erasures-to-confirm",
        "/api/member-departures/{id}/customers/{contact_id}/requests",
        "/api/member-departures/{id}",
        "/api/member-departures/{id}/deals/{deal_id}/commission",
        "/api/member-departures/{id}/deals/{deal_id}/contest-answer",
        "/api/deals/{id}/reopen",
        "/api/leads/{id}",
        "/api/contacts/{id}/timeline",
        "/api/deals/{id}/timeline",
        "/api/activities",
        "/api/activities/{id}",
        "/api/proposals/open",
        "/api/follow-ups",
        "/api/follow-ups/{id}",
        "/api/follow-ups/{id}/complete",
        "/api/contact-documents",
        "/api/contact-documents/{id}",
        "/api/contact-documents/{id}/reveals",
        "/api/contact-documents/{id}/previews",
        "/api/contacts/{id}/labels",
        "/api/deals/{id}/labels",
        "/api/deals/{id}/checklist",
        "/api/deals/{id}/checklist/{item_id}",
        "/api/labels",
        "/api/labels/{id}",
        "/api/contract-templates",
        "/api/contract-templates/{id}",
        "/api/lead-forms",
        "/api/lead-forms/{id}",
        "/api/lead-forms/{id}/key",
        "/api/public/lead-forms/{key}/leads",
        "/api/deals/{id}/possible-duplicate",
        "/api/contacts/{id}/consents",
        "/api/contacts/{id}/merge",
        "/api/contacts/{id}/merge-comparison",
        "/api/contacts/{id}/exports",
        "/api/contacts/{id}/anonymize",
        "/api/contacts/{id}/referral",
        "/api/contacts/{id}/referral/remove",
        "/api/contacts/{id}/referral/validity",
        "/api/contacts/{id}/referrals-made",
        "/api/properties/{id}/referral",
        "/api/properties/{id}/referral/remove",
        "/api/properties/{id}/referral/validity",
        "/api/properties/referred-by/{contact_id}",
        "/api/properties/searches",
        "/api/contacts/{id}/property-search",
        "/api/contacts/{id}/matching-properties",
        "/api/properties/{id}/matching-contacts",
        "/api/properties/{id}/visits",
    ] {
        assert!(doc["paths"].get(path).is_some(), "missing {path}");
    }
}

#[sqlx::test(migrations = false)]
async fn audit_recorded_event_is_stored_once_even_if_dispatched_twice(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let workspace_id = ana.workspace_id;
    let writer = Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Web);
    let event = AuditEntry::new(
        &writer,
        AuditAction::Created,
        "property",
        Uuid::now_v7(),
        AuditChanges::new().value("title", "Casa"),
    )
    .into_event(workspace_id)
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    outbox::publish(&mut tx, &event).await.unwrap();
    tx.commit().await.unwrap();
    let consumers = dispatcher::Consumers::new(&pool);

    assert_eq!(
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
        1
    );
    assert_eq!(
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
        0
    );
    sqlx::query("UPDATE kernel.outbox SET processed_at = NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
        1
    );

    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM audit.records WHERE event_id = $1")
        .bind(event.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 1);

    let router = router(pool);
    let session = ana.sign_in(&router).await;
    let (status, body) = get_as(&router, &session, "/api/audit-records").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["meta"],
        json!({ "page": 1, "per_page": 20, "total": 1 })
    );
    assert_eq!(body["data"][0]["actor_id"], json!(writer.user_id()));
    assert_eq!(body["data"][0]["channel"], "web");

    let id = body["data"][0]["id"].as_str().unwrap();
    let uri = format!("/api/audit-records/{id}");
    let (status, _) = get_as(&router, &session, &uri).await;
    assert_eq!(status, StatusCode::OK);
    let session = bia.sign_in(&router).await;
    let (status, _) = get_as(&router, &session, &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn health_checks_the_database(pool: PgPool) {
    let (status, body) = get(router(pool), "/api/health").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn audit_record_by_id_returns_401_when_signed_out() {
    let (status, body) = get(
        router(unreachable_pool()),
        &format!("/api/audit-records/{}", Uuid::now_v7()),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthorized");
}

#[sqlx::test(migrations = false)]
async fn failed_delivery_keeps_the_event_pending_and_others_still_go_through(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let broken = outbox::OutboxEvent::new(workspace_id, "audit.recorded", json!({ "bad": true }));
    let writer = Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Web);
    let good = AuditEntry::new(
        &writer,
        AuditAction::Created,
        "property",
        Uuid::now_v7(),
        AuditChanges::new(),
    )
    .into_event(workspace_id)
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    for event in [&broken, &good] {
        outbox::publish(&mut tx, event).await.unwrap();
    }
    tx.commit().await.unwrap();
    let consumers = dispatcher::Consumers::new(&pool);

    assert_eq!(
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
        1
    );

    let pending: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM kernel.outbox WHERE processed_at IS NULL ORDER BY occurred_at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(pending, vec![broken.id]);
}

#[sqlx::test(migrations = false)]
async fn dispatcher_skips_events_locked_by_another_worker(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let writer = Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Web);
    let event = AuditEntry::new(
        &writer,
        AuditAction::Created,
        "property",
        Uuid::now_v7(),
        AuditChanges::new(),
    )
    .into_event(workspace_id)
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    outbox::publish(&mut tx, &event).await.unwrap();
    tx.commit().await.unwrap();
    let consumers = dispatcher::Consumers::new(&pool);

    let mut other_worker = pool.begin().await.unwrap();
    assert_eq!(
        outbox::lock_pending(&mut other_worker, &consumers.event_types(), 50)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
        0
    );
    other_worker.rollback().await.unwrap();

    assert_eq!(
        dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn more_than_one_batch_of_poison_backs_off_and_does_not_block_valid_events(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let writer = Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Web);
    let mut tx = pool.begin().await.unwrap();
    for _ in 0..120 {
        let poison =
            outbox::OutboxEvent::new(workspace_id, "audit.recorded", json!({ "bad": true }));
        outbox::publish(&mut tx, &poison).await.unwrap();
    }
    let good = AuditEntry::new(
        &writer,
        AuditAction::Created,
        "property",
        Uuid::now_v7(),
        AuditChanges::new(),
    )
    .into_event(workspace_id)
    .unwrap();
    outbox::publish(&mut tx, &good).await.unwrap();
    tx.commit().await.unwrap();
    sqlx::query(
        "UPDATE kernel.outbox SET next_attempt_at = now() - interval '1 minute' WHERE id <> $1",
    )
    .bind(good.id)
    .execute(&pool)
    .await
    .unwrap();
    let consumers = dispatcher::Consumers::new(&pool);

    let mut delivered = Vec::new();
    for _ in 0..3 {
        delivered.push(dispatcher::dispatch_once(&pool, &consumers).await.unwrap());
    }

    assert_eq!(delivered, vec![0, 0, 1]);
    let backed_off: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE processed_at IS NULL AND failed_at IS NULL \
         AND attempts >= 1 AND last_error IS NOT NULL AND next_attempt_at > occurred_at",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(backed_off, 120);
}

#[sqlx::test(migrations = false)]
async fn event_is_marked_failed_after_max_attempts_and_leaves_the_queue(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let poison = outbox::OutboxEvent::new(Uuid::now_v7(), "audit.recorded", json!({ "bad": true }));
    let mut tx = pool.begin().await.unwrap();
    outbox::publish(&mut tx, &poison).await.unwrap();
    tx.commit().await.unwrap();
    let consumers = dispatcher::Consumers::new(&pool);

    for attempt in 1..=outbox::MAX_ATTEMPTS + 1 {
        sqlx::query("UPDATE kernel.outbox SET next_attempt_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            dispatcher::dispatch_once(&pool, &consumers).await.unwrap(),
            0
        );
        let state: (i32, bool, Option<String>) = sqlx::query_as(
            "SELECT attempts, failed_at IS NOT NULL, last_error FROM kernel.outbox WHERE processed_at IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            state,
            (
                attempt.min(outbox::MAX_ATTEMPTS),
                attempt >= outbox::MAX_ATTEMPTS,
                Some("internal error: invalid audit.recorded payload: Data".into())
            )
        );
    }
}

#[tokio::test]
async fn every_kernel_event_has_a_consumer() {
    let mut known = dispatcher::Consumers::new(&unreachable_pool()).event_types();
    known.sort_unstable();
    let mut declared = outbox::EVENT_TYPES.to_vec();
    declared.sort_unstable();

    assert_eq!(known, declared);
}

#[sqlx::test(migrations = false)]
async fn publish_refuses_an_event_name_the_kernel_does_not_declare(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    for event_type in ["deal.close", "Deal.closed", ""] {
        let typo = OutboxEvent::new(Uuid::now_v7(), event_type, json!({}));
        assert!(outbox::publish(&mut tx, &typo).await.is_err());
    }
    for event_type in outbox::EVENT_TYPES {
        let event = OutboxEvent::new(Uuid::now_v7(), event_type, json!({}));
        outbox::publish(&mut tx, &event).await.unwrap();
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&mut *tx)
        .await
        .unwrap();

    assert_eq!(stored, outbox::EVENT_TYPES.len() as i64);
}

#[derive(Clone, Default)]
struct RecordingConsumer {
    received: Arc<Mutex<Vec<OutboxEvent>>>,
}

#[async_trait::async_trait]
impl dispatcher::EventConsumer for RecordingConsumer {
    async fn consume(&self, event: &OutboxEvent) -> Result<(), UseCaseError> {
        self.received.lock().unwrap().push(event.clone());
        Ok(())
    }
}

#[sqlx::test(migrations = false)]
async fn an_event_without_a_consumer_waits_untouched_until_one_exists(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let mut tx = pool.begin().await.unwrap();
    for _ in 0..60 {
        let closed = OutboxEvent::new(workspace_id, DEAL_CLOSED, json!({}));
        outbox::publish(&mut tx, &closed).await.unwrap();
    }
    let reopened = OutboxEvent::new(workspace_id, DEAL_REOPENED, json!({}));
    outbox::publish(&mut tx, &reopened).await.unwrap();
    let workspace_created = OutboxEvent::new(workspace_id, WORKSPACE_CREATED, json!({}));
    outbox::publish(&mut tx, &workspace_created).await.unwrap();
    tx.commit().await.unwrap();

    let consumers =
        dispatcher::Consumers::default().with(WORKSPACE_CREATED, RecordingConsumer::default());
    let mut delivered = 0;
    for _ in 0..=outbox::MAX_ATTEMPTS {
        sqlx::query("UPDATE kernel.outbox SET next_attempt_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        delivered += dispatcher::dispatch_once(&pool, &consumers).await.unwrap();
    }
    let untouched: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE event_type LIKE 'deal.%' AND attempts = 0 \
         AND processed_at IS NULL AND failed_at IS NULL AND last_error IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(delivered, 1);
    assert_eq!(untouched, 61);

    let finance = RecordingConsumer::default();
    let consumers = dispatcher::Consumers::default().with(DEAL_CLOSED, finance.clone());
    while dispatcher::dispatch_once(&pool, &consumers).await.unwrap() > 0 {}

    let received = finance.received.lock().unwrap().clone();
    assert_eq!(received.len(), 60);
    assert!(
        received
            .iter()
            .all(|event| event.event_type == DEAL_CLOSED && event.workspace_id == workspace_id)
    );
    let pending: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM kernel.outbox WHERE processed_at IS NULL")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(pending, vec![reopened.id]);
}

#[sqlx::test(migrations = false)]
async fn finance_audit_records_exist_only_for_the_owner(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let bia = Person::bia(&pool, "admin").await;
    let writer = Actor::new(bia.user_id, bia.workspace_id, vec![], Channel::Web);
    let mut tx = pool.begin().await.unwrap();
    for entity in ["finance.entry", "property"] {
        let changes = AuditChanges::new().value("amount_cents", 12_345);
        let event = AuditEntry::new(
            &writer,
            AuditAction::Created,
            entity,
            Uuid::now_v7(),
            changes,
        )
        .into_event(bia.workspace_id)
        .unwrap();
        outbox::publish(&mut tx, &event).await.unwrap();
    }
    tx.commit().await.unwrap();
    dispatch_all(&pool).await;
    let id: Uuid =
        sqlx::query_scalar("SELECT id FROM audit.records WHERE entity = 'finance.entry'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let router = router(pool.clone());
    let session = bia.sign_in(&router).await;
    let list = "/api/audit-records?entity=finance.entry";
    let record = format!("/api/audit-records/{id}");

    for (role, finance_granted, total, status) in [
        ("admin", false, 0, StatusCode::NOT_FOUND),
        ("admin", true, 0, StatusCode::NOT_FOUND),
        ("owner", false, 1, StatusCode::OK),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1, finance_granted = $2 WHERE user_id = $3")
            .bind(role)
            .bind(finance_granted)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let (_, listed) = get_as(&router, &session, list).await;
        assert_eq!(listed["meta"]["total"], total, "{role} {finance_granted}");
        assert_eq!(listed["data"].as_array().unwrap().len(), total);
        let (opened, _) = get_as(&router, &session, &record).await;
        assert_eq!(opened, status, "{role} {finance_granted}");
        let (_, properties) = get_as(&router, &session, "/api/audit-records?entity=property").await;
        assert_eq!(properties["meta"]["total"], 1);
    }
}

#[sqlx::test(migrations = false)]
async fn a_route_outside_auth_can_limit_by_client_address(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let auth = auth_context(
        pool,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let limiter = auth.rate_limiter();
    let limit = RateLimit::daily("invented_per_ip", 1);
    let router = Router::new()
        .route(
            "/",
            axum::routing::get(async move |client_ip: ClientIp| {
                limiter
                    .reserve(&[(limit, &client_ip.limit_subject())], clock::now())
                    .await
                    .map(|_| ())
            }),
        )
        .layer(axum::middleware::from_fn_with_state(
            auth,
            auth::resolve_client_ip,
        ));

    for (address, expected) in [
        ([192, 0, 2, 1], StatusCode::OK),
        ([192, 0, 2, 1], StatusCode::TOO_MANY_REQUESTS),
        ([192, 0, 2, 2], StatusCode::OK),
    ] {
        let mut request = Request::get("/").body(Body::empty()).unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from((address, 4000))));
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), expected, "{address:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn retry_delay_doubles_up_to_one_hour(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let event = outbox::OutboxEvent::new(Uuid::now_v7(), DEAL_CLOSED, json!({}));
    let mut tx = pool.begin().await.unwrap();
    outbox::publish(&mut tx, &event).await.unwrap();

    let mut delays = Vec::new();
    for _ in 0..13 {
        outbox::mark_failed_attempt(&mut tx, event.id, "boom")
            .await
            .unwrap();
        let delay: i64 = sqlx::query_scalar(
            "SELECT extract(epoch FROM next_attempt_at - now())::bigint FROM kernel.outbox",
        )
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        delays.push(delay);
    }

    assert_eq!(
        delays,
        vec![2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 3600, 3600]
    );
}

#[sqlx::test(migrations = false)]
async fn healthcheck_passes_only_when_the_api_answers_200(pool: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let router = router(pool.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let check = |addr: String| async move {
        tokio::task::spawn_blocking(move || healthcheck::run(&addr))
            .await
            .unwrap()
    };

    assert!(check(addr.clone()).await.is_ok());

    pool.close().await;
    assert_eq!(
        check(addr.clone()).await.unwrap_err().to_string(),
        "unhealthy: HTTP/1.1 500"
    );

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    assert!(check(addr).await.is_err());
    assert!(check("0.0.0.0".into()).await.is_err());
}

#[sqlx::test(migrations = false)]
async fn workspace_created_twice_gives_one_audited_subscription_and_the_plan_becomes_ready(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let workspace_id = ana.workspace_id;
    let ana = ana.sign_in(&router).await;
    let bia = Person::bia(&pool, "owner").await.sign_in(&router).await;
    let subscription = async |session: &str| {
        let (status, body) = get_as(&router, session, "/api/subscription").await;
        assert_eq!(status, StatusCode::OK);
        body["data"].clone()
    };
    let preparing = subscription(&ana).await;
    assert_eq!(preparing["status"], "preparing");
    assert_eq!(preparing["plan"], Value::Null);
    assert_eq!(preparing["usage"]["published_properties"], 0);

    let event = outbox::OutboxEvent::new(workspace_id, "workspace.created", json!({}));
    let mut tx = pool.begin().await.unwrap();
    outbox::publish(&mut tx, &event).await.unwrap();
    tx.commit().await.unwrap();
    let consumers = dispatcher::Consumers::new(&pool);
    dispatcher::dispatch_once(&pool, &consumers).await.unwrap();
    sqlx::query("UPDATE kernel.outbox SET processed_at = NULL WHERE id = $1")
        .bind(event.id)
        .execute(&pool)
        .await
        .unwrap();
    dispatch_all(&pool).await;

    let stored: Vec<Uuid> = sqlx::query_scalar("SELECT workspace_id FROM billing.subscriptions")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored, vec![workspace_id]);
    let audited: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT workspace_id, channel, action, entity FROM audit.records WHERE entity <> 'session'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        audited,
        vec![(
            workspace_id,
            "system".into(),
            "created".into(),
            "subscription".into()
        )]
    );

    let ready = subscription(&ana).await;
    assert_eq!(ready["status"], "active");
    assert!(ready["plan"]["name"].is_string());
    assert_eq!(ready["plan"]["published_properties_limit"], Value::Null);
    assert_eq!(ready["plan"]["received_leads_limit"], Value::Null);
    assert_eq!(ready["plan"].as_object().unwrap().len(), 3);
    assert_eq!(subscription(&bia).await["status"], "preparing");
}

#[sqlx::test(migrations = false)]
async fn usage_counts_each_invented_event_once_and_only_for_its_workspace(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let router = router(pool.clone());
    let workspace_id = ana.workspace_id;
    let consumer = billing::UsageConsumer::new(pool.clone());
    let published = outbox::OutboxEvent::new(workspace_id, "invented.published", json!({}));
    let lead = outbox::OutboxEvent::new(workspace_id, "invented.lead", json!({}));
    for _ in 0..2 {
        consumer
            .handle(&published, billing::UsageMetric::PublishedProperties)
            .await
            .unwrap();
        consumer
            .handle(&lead, billing::UsageMetric::ReceivedLeads)
            .await
            .unwrap();
    }

    for (person, count) in [(ana, 1), (bia, 0)] {
        let session = person.sign_in(&router).await;
        let (status, body) = get_as(&router, &session, "/api/subscription").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"]["usage"]["published_properties"], count);
        assert_eq!(body["data"]["usage"]["received_leads"], count);
    }
}

#[tokio::test]
async fn subscription_returns_401_when_signed_out() {
    let (status, body) = get(router(unreachable_pool()), "/api/subscription").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthorized");
}

#[sqlx::test(migrations = false)]
async fn subscription_returns_403_without_billing_read(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::bia(&pool, "broker").await.sign_in(&router).await;

    let (status, body) = get_as(&router, &session, "/api/subscription").await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "forbidden");
}

/// A new route enters here by itself, from the contract.
#[tokio::test]
async fn every_route_asks_for_a_session_except_the_ones_of_the_list() {
    let router = router(unreachable_pool());
    let open = [
        crate::terms_routes::WITHOUT_SIGNING_IN,
        // Signing out twice is not an error: it only clears the cookies.
        &[("GET", "/api/terms"), ("POST", "/api/sign-out")],
    ]
    .concat();
    let mut wrong = Vec::new();
    for (method, path) in assistant_locks::operations() {
        if open.contains(&(method.as_str(), path.as_str())) {
            continue;
        }
        let uri = assistant_locks::with_ids(&path);
        let (status, body) = call(&router, "", &method, &uri, json!({})).await;
        if (status, &body["error"]["code"]) != (401, &json!("unauthorized")) {
            wrong.push(format!("{method} {path} {status} {body}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn the_contract_is_answered_whole_every_time() {
    let router = router(unreachable_pool());
    let contract = serde_json::to_value(http::ApiDoc::openapi()).unwrap();
    for _ in 0..2 {
        let request = Request::get("/api/openapi.json").body(Body::empty());
        let response = router.clone().oneshot(request.unwrap()).await.unwrap();
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        // Not `assert_eq`, which would print the whole of it twice.
        assert!(serde_json::from_slice::<Value>(&body).unwrap() == contract);
    }
}

#[tokio::test]
async fn no_answer_of_the_api_may_be_cached() {
    for (method, uri, site, status) in [
        ("GET", "/api/openapi.json", "same-origin", 200),
        ("GET", "/api/me", "same-origin", 401),
        ("POST", "/api/sign-out", "cross-site", 403),
        ("GET", "/api/nope", "same-origin", 404),
        ("GET", "/nope", "same-origin", 404),
        ("DELETE", "/api/health", "same-origin", 405),
        ("GET", "/api/health", "same-origin", 500),
    ] {
        let request = Request::builder().method(method).uri(uri);
        let request = request.header("sec-fetch-site", site).body(Body::empty());
        let response = router(unreachable_pool()).oneshot(request.unwrap()).await;
        let response = response.unwrap();

        assert_eq!(response.status().as_u16(), status, "{method} {uri}");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    }
}

async fn post(router: &Router, uri: &str, cookies: &str, body: Value) -> (StatusCode, String) {
    let mut request = Request::post(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, cookies)
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(body.to_string()))
        .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4000))));
    let response = router.clone().oneshot(request).await.unwrap();
    let set_cookies: Vec<&str> = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|cookie| cookie.to_str().unwrap().split(';').next())
        .collect();
    (response.status(), set_cookies.join("; "))
}

#[sqlx::test(migrations = false)]
async fn a_real_sign_up_opens_a_workspace_with_subscription_and_masked_audit(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let email_gateway = Arc::new(InMemoryEmailGateway::default());
    let whatsapp_gateway = Arc::new(InMemoryWhatsAppGateway::default());
    let router = router_with(
        pool.clone(),
        email_gateway.clone(),
        whatsapp_gateway.clone(),
    );
    let body = json!({
        "name": "Pessoa Inventada",
        "email": "ana@example.com",
        "phone": "62900000001",
        "password": "senhalonga1!",
        "terms": true,
        "terms_version": "0.1"
    });
    let (status, sign_up) = post(&router, "/api/sign-ups", "", body).await;
    assert!(status.is_success());
    let text = email_gateway.sent().pop().unwrap().text;
    let email_code = text
        .split(|character: char| !character.is_ascii_digit())
        .find(|digits| digits.len() == 6)
        .unwrap()
        .to_string();
    let phone_code = whatsapp_gateway.sent().pop().unwrap().1;
    let mut session = String::new();
    for (channel, code) in [("email", email_code), ("phone", phone_code)] {
        let uri = format!("/api/sign-ups/current/{channel}/confirm");
        let (status, cookies) = post(&router, &uri, &sign_up, json!({ "code": code })).await;
        assert_eq!(status, StatusCode::OK);
        session = cookies;
    }

    let body = json!({ "name": "Conta", "document_type": "cpf", "document": "529.982.247-25" });
    let (status, _) = post(&router, "/api/workspaces", "", body.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = post(&router, "/api/workspaces", &session, body).await;
    assert_eq!(status, StatusCode::CREATED);
    dispatch_all(&pool).await;

    let response = router
        .clone()
        .oneshot(
            Request::get("/api/profile")
                .header(header::COOKIE, &session)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let profile: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        profile["data"]["private"]["document"],
        json!({ "type": "cpf", "ending": "25" })
    );

    let response = router
        .oneshot(
            Request::get("/api/subscription")
                .header(header::COOKIE, session)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let subscription: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(subscription["data"]["status"], "active");
    let changes: Value = sqlx::query_scalar(
        "SELECT changes FROM audit.records WHERE entity = 'workspace' AND action = 'created'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(changes["holder_document"], "•••••••••25");
}

async fn send(
    router: &Router,
    method: &str,
    uri: &str,
    cookies: &str,
    body: Value,
) -> (String, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .header("cookie", cookies)
        .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{uri}");
    let cookies = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|cookie| cookie.to_str().unwrap().split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (cookies, serde_json::from_slice(&bytes).unwrap())
}

async fn create_app_role(pool: &PgPool) {
    sqlx::raw_sql(
        "DO $$ BEGIN CREATE ROLE imobflix_app; \
         EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn app_role_pool(pool: &PgPool) -> PgPool {
    migrate(pool).await.unwrap();
    create_app_role(pool).await;
    grant_app_role(pool).await.unwrap();
    let options = (*pool.connect_options())
        .clone()
        .options([("role", "imobflix_app")]);
    PgPoolOptions::new().connect_with(options).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_app_role_cannot_alter_the_schema_nor_rewrite_the_audit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    sqlx::raw_sql("GRANT UPDATE, DELETE ON audit.records TO imobflix_app")
        .execute(&app)
        .await
        .unwrap();
    for statement in [
        "UPDATE audit.records SET action = 'x'",
        "DELETE FROM audit.records",
        "UPDATE auth.workspaces SET name = 'x'",
        "UPDATE auth.workspaces SET kind = 'agency'",
        "UPDATE auth.rule_acceptances SET hold_days = 1",
        "DELETE FROM auth.rule_acceptances",
        "UPDATE auth.terms_acceptances SET accepted_at = now()",
        "DELETE FROM auth.terms_acceptances",
        "DELETE FROM auth.terms_notices",
        "UPDATE auth.terms_emails SET version = 'x'",
        "INSERT INTO auth.platform_members VALUES (gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), now(), NULL)",
        "UPDATE auth.platform_members SET removed_at = NULL",
        "DELETE FROM auth.platform_members",
        "UPDATE auth.platform_entries SET expires_at = now()",
        "DELETE FROM auth.platform_entries",
        "UPDATE auth.creci_check_events SET team_user_id = NULL",
        "DELETE FROM auth.creci_check_events",
        "UPDATE auth.creci_case_views SET team_user_id = gen_random_uuid()",
        "DELETE FROM auth.creci_case_views",
        "DELETE FROM auth.creci_checks",
        "TRUNCATE audit.records",
        "DELETE FROM kernel.outbox",
        "DELETE FROM finance.entries",
        "DELETE FROM properties.properties",
        "DELETE FROM properties.side_requests",
        "UPDATE properties.price_changes SET to_cents = 1",
        "DELETE FROM properties.history",
        "DELETE FROM properties.developments",
        "UPDATE properties.development_files SET file_name = 'x'",
        "DELETE FROM properties.floor_plans",
        "UPDATE properties.development_history SET kind = 'removed'",
        "DELETE FROM properties.development_history",
        "UPDATE properties.price_list_changes SET to_price_cents = 1",
        "DELETE FROM properties.price_list_changes",
        "DELETE FROM properties.units",
        "DELETE FROM properties.unit_reservations",
        "UPDATE properties.unit_history SET kind = 'removed'",
        "DELETE FROM properties.unit_history",
        "UPDATE finance.actions SET record_ids = '{}'",
        "UPDATE finance.book_access SET member_id = book_id",
        "UPDATE kernel.outbox SET payload = '{}'",
        "UPDATE billing.plans SET monthly_price_cents = 0",
        "UPDATE assistant.account_choices SET enabled = true",
        "DELETE FROM assistant.person_acceptances",
        "UPDATE assistant.personal_book_choices SET enabled = true",
        "DELETE FROM assistant.personal_book_choices",
        "UPDATE assistant.messages SET body = 'x'",
        "UPDATE assistant.conversations SET member_id = id",
        "UPDATE assistant.conversation_records SET record_id = conversation_id",
        "DELETE FROM assistant.conversation_records",
        "UPDATE assistant.model_calls SET reserved_micros = 1",
        "UPDATE assistant.model_calls SET business_day = now()",
        "DELETE FROM assistant.model_calls",
        "UPDATE assistant.spend_warnings SET warned_at = now()",
        "DELETE FROM assistant.spend_warnings",
        "UPDATE dashboards.dashboards SET member_id = id",
        "DELETE FROM sites.sites",
        "DELETE FROM sites.addresses",
        "UPDATE sites.addresses SET site_id = workspace_id",
        "INSERT INTO sites.retired_addresses VALUES ('x', now())",
        "DELETE FROM sites.retired_addresses",
        "TRUNCATE sites.templates",
        "UPDATE dashboards.dashboards SET workspace_id = id",
        "UPDATE properties.catalogue_offers SET held_at = NULL",
        "UPDATE properties.catalogue_offers SET property_id = id",
        "UPDATE properties.catalogue_audiences SET reader_workspace_id = offer_id",
        "UPDATE properties.catalogue_accesses SET reader_workspace_id = offer_id",
        "DELETE FROM properties.catalogue_accesses",
        "UPDATE properties.catalogue_offer_photos SET catalogue_key = offer_id",
        "UPDATE catalogue.participants SET workspace_id = workspace_id",
        "DELETE FROM catalogue.participants",
        "UPDATE catalogue.daily_totals SET workspace_id = workspace_id",
        "DELETE FROM catalogue.address_requests",
        "UPDATE catalogue.address_openings SET opened_on = opened_on",
        "DELETE FROM catalogue.address_openings",
        "UPDATE catalogue.readings SET read_on = read_on",
        "UPDATE catalogue.showings SET shown_on = shown_on",
        "INSERT INTO catalogue.blocks VALUES (gen_random_uuid(), now())",
        "UPDATE catalogue.blocks SET blocked_at = now()",
        "DELETE FROM catalogue.blocks",
        "SELECT * FROM auth._sqlx_migrations",
        "ALTER TABLE audit.records ADD COLUMN x INT",
        "ALTER TABLE audit.records DISABLE TRIGGER ALL",
        "DROP TABLE auth.users",
        "CREATE TABLE audit.x (id INT)",
        "CREATE TABLE public.x (id INT)",
        "CREATE SCHEMA x",
        "CREATE ROLE imobflix_other",
    ] {
        let error = sqlx::raw_sql(statement).execute(&app).await.unwrap_err();
        let code = error.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("42501"), "{statement}: {error}");
    }
    let forget = "UPDATE assistant.model_calls SET user_id = NULL WHERE user_id IS NOT NULL";
    sqlx::raw_sql(forget).execute(&app).await.unwrap();
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_app_role_signs_in_and_delivers_the_audit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let router = router(app.clone());
    let session = ana.sign_in(&router).await;
    let invitation = json!({ "email": "nova@example.com", "role": "broker" });
    let (status, _) = call(&router, &session, "POST", "/api/invitations", invitation).await;
    assert_eq!(status, 201);

    let delivered = dispatcher::dispatch_once(&app, &dispatcher::Consumers::new(&app)).await;

    assert_eq!(delivered.unwrap(), 1);
    let (status, body) = get_as(&router, &session, "/api/audit-records").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"][0]["action"], "created");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn every_table_has_a_grant_for_the_app_role(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let forgotten: Vec<String> = sqlx::query_scalar(
        "SELECT oid::regclass::text FROM pg_class \
         WHERE relkind IN ('r', 'p') AND relname <> '_sqlx_migrations' \
         AND relnamespace::regnamespace::text NOT IN ('pg_catalog', 'information_schema') \
         AND oid <> 'auth.account_closures'::regclass \
         AND NOT (has_schema_privilege('imobflix_app', relnamespace, 'USAGE') \
         AND has_table_privilege('imobflix_app', oid, 'SELECT') \
         AND (has_any_column_privilege('imobflix_app', oid, 'INSERT') \
         OR oid IN ('billing.plans'::regclass, 'auth.platform_members'::regclass, 'customers.erased_accounts'::regclass, \
         'sites.retired_addresses'::regclass, 'catalogue.blocks'::regclass)))",
    )
    .fetch_all(&app)
    .await
    .unwrap();

    assert_eq!(forgotten, Vec::<String>::new());
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_workspace_that_already_existed_gets_its_own_stages_on_the_first_read(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let bia = Person::bia(&pool, "finance").await.sign_in(&router).await;

    let (status, first) = get_as(&router, &ana, "/api/stages").await;

    assert_eq!(status, StatusCode::OK);
    let stages: Vec<(&str, &str)> = first["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stage| {
            (
                stage["name"].as_str().unwrap(),
                stage["kind"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        stages,
        [
            ("Novo", "new"),
            ("Em contato", "open"),
            ("Visita", "open"),
            ("Proposta", "open"),
            ("Documentação", "documentation"),
            ("Fechado", "closed"),
            ("Perdido", "lost"),
        ]
    );
    assert_eq!(get_as(&router, &ana, "/api/stages").await.1, first);
    let (forbidden, _) = get_as(&router, &bia, "/api/stages").await;
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    let (signed_out, _) = get_as(&router, "", "/api/stages").await;
    assert_eq!(signed_out, StatusCode::UNAUTHORIZED);

    sqlx::query("UPDATE auth.members SET role = 'broker' WHERE role = 'finance'")
        .execute(&pool)
        .await
        .unwrap();
    let (_, other) = get_as(&router, &bia, "/api/stages").await;
    assert_eq!(other["data"].as_array().unwrap().len(), 7);
    assert_ne!(other["data"][0]["id"], first["data"][0]["id"]);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_member_directory_keeps_who_left_and_lists_each_person_once(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let add = async |deleted: bool| -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at, deleted_at) \
             VALUES ($1, $2, $3, 'broker', now(), now(), CASE WHEN $4 THEN now() END) RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(ana.workspace_id)
        .bind(bia.user_id)
        .bind(deleted)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let directory = AuthMemberDirectory::new(pool.clone());
    let bia_in_ana = async || -> Member {
        let members = directory.list(ana.workspace_id).await.unwrap();
        assert_eq!(members.len(), 2);
        let owner = members.iter().find(|member| member.user_id == ana.user_id);
        assert!(owner.is_some_and(|member| member.is_owner && member.is_active));
        members
            .into_iter()
            .find(|member| member.user_id == bia.user_id)
            .unwrap()
    };
    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE workspace_id = $1")
        .bind(bia.workspace_id)
        .execute(&pool)
        .await
        .unwrap();

    let left = add(true).await;
    let expected = Member {
        id: left,
        user_id: bia.user_id,
        name: "Pessoa Inventada".into(),
        is_owner: false,
        is_active: false,
        is_in_agency: false,
        sees_all_customers: true,
    };
    assert_eq!(bia_in_ana().await, expected);

    let back = add(false).await;
    let expected = Member {
        id: back,
        is_active: true,
        ..expected
    };
    assert_eq!(bia_in_ana().await, expected);
}

#[sqlx::test(migrations = false)]
async fn customer_values_reach_neither_the_outbox_nor_the_audit_records(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let person = json!({
        "name": "Nome Reservado",
        "whatsapp": "62987654321",
        "email": "reservado@example.com",
        "document": { "type": "cpf", "value": "111.444.777-35" },
        "rg": "7654321",
        "rg_issuer": "Órgão Reservado",
        "birth_date": "1971-08-19",
        "marital_status": "widowed",
        "profession": "Profissão Reservada",
        "zip_code": "74987-654",
        "street": "Rua Reservada",
        "number": "S/N 9871",
        "complement": "Bloco Reservado",
        "district": "Bairro Reservado",
        "city": "Cidade Reservada",
        "notes": "Anotação reservada",
    });
    let (status, _) = post(&router, "/api/contacts", &session, person).await;
    assert_eq!(status, StatusCode::CREATED);
    let id: Uuid = sqlx::query_scalar("SELECT id FROM customers.contacts")
        .fetch_one(&pool)
        .await
        .unwrap();
    let uri = format!("/api/contacts/{id}");
    let reveals = format!("{uri}/reveals");
    for (method, uri, body) in [
        (
            "PATCH",
            &uri,
            json!({ "version": 1, "whatsapp": "62912345678", "email": "trocado@example.com",
                    "document": { "type": "cnpj", "value": "12.ABC.345/01DE-35" },
                    "rg": "998877665", "notes": "Outra reservada" }),
        ),
        ("POST", &reveals, json!({ "field": "document" })),
        ("POST", &reveals, json!({ "field": "rg" })),
        ("DELETE", &uri, json!({})),
    ] {
        send(&router, method, uri, &session, body).await;
    }

    dispatch_all(&pool).await;

    let records: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit.records WHERE entity = 'contact'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(records, 5);
    let stored: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg((payload->'changes')::text, ' ') FROM kernel.outbox) \
         || (SELECT string_agg(changes::text, ' ') FROM audit.records)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let stored = stored.to_lowercase();
    for original in [
        "reservad",
        "987654321",
        "912345678",
        "trocado",
        "11144477735",
        "111.444.777-35",
        "12abc34501de35",
        "7654321",
        "998877665",
        "1971-08-19",
        "19/08/1971",
        "widowed",
        "74987654",
        "74987-654",
        "s/n 9871",
    ] {
        assert!(!stored.contains(original), "{original}: {stored}");
    }
    assert!(stored.contains("•35"), "{stored}");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn reveals_of_customers_and_of_the_profile_are_counted_apart(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let person = json!({ "name": "Caio Inventado", "whatsapp": "62900000001", "rg": "1234567" });
    post(&router, "/api/contacts", &session, person).await;
    let id: Uuid = sqlx::query_scalar("SELECT id FROM customers.contacts")
        .fetch_one(&pool)
        .await
        .unwrap();
    let uri = format!("/api/contacts/{id}/reveals");
    let body = json!({ "field": "rg" });

    for _ in 0..30 {
        let (status, _) = post(&router, &uri, &session, body.clone()).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = post(&router, &uri, &session, body).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let profile = json!({ "field": "document" });
    let (status, _) = post(&router, "/api/profile/reveals", &session, profile).await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn the_app_role_can_take_the_locks_an_entry_needs(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    for statement in [
        "SELECT id FROM finance.books FOR SHARE",
        "SELECT id FROM finance.categories FOR SHARE",
        "SELECT id FROM finance.subcategories FOR SHARE",
        "SELECT id FROM finance.accounts FOR SHARE",
        "SELECT id FROM finance.cards FOR SHARE",
        "SELECT id FROM finance.entries FOR UPDATE",
        "SELECT id FROM finance.transfers FOR UPDATE",
        "SELECT id FROM finance.accounts FOR UPDATE",
        "DELETE FROM finance.statement_imports",
        "DELETE FROM finance.imported_lines",
        "DELETE FROM finance.book_access",
    ] {
        let allowed = sqlx::raw_sql(statement).execute(&app).await;
        assert!(allowed.is_ok(), "{statement}: {allowed:?}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn every_finance_route_refuses_who_has_no_finance_access(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let bia = Person::bia(&pool, "broker").await.sign_in(&router).await;
    let doc = serde_json::to_value(http::ApiDoc::openapi()).unwrap();
    let mut visited = 0;
    for (path, operations) in doc["paths"].as_object().unwrap() {
        if !path.starts_with("/api/finance") {
            continue;
        }
        let uri: Vec<String> = path
            .split('/')
            .map(|part| match part.starts_with('{') {
                true => Uuid::now_v7().to_string(),
                false => part.into(),
            })
            .collect();
        for method in operations.as_object().unwrap().keys() {
            if !["get", "post", "put", "patch", "delete"].contains(&method.as_str()) {
                continue;
            }
            let request = Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(uri.join("/"))
                .header("sec-fetch-site", "same-origin")
                .header(header::COOKIE, &bia)
                .body(Body::empty())
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
            visited += 1;
        }
    }
    assert!(visited >= 99, "{visited}");
}

#[sqlx::test(migrations = false)]
async fn only_the_owner_creates_a_book_and_the_access_follows_the_member(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "admin").await;
    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(ana.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let set_member = async |role: &str, finance_granted: bool| {
        sqlx::query("UPDATE auth.members SET role = $1, finance_granted = $2 WHERE user_id = $3")
            .bind(role)
            .bind(finance_granted)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
    };
    let owner = ana.sign_in(&router).await;
    let member = bia.sign_in(&router).await;
    let new_book = || json!({ "action_id": Uuid::now_v7(), "name": "Empresa", "kind": "business" });

    for (role, finance_granted) in [
        ("admin", false),
        ("admin", true),
        ("broker", false),
        ("broker", true),
        ("finance", false),
        ("assistant", false),
    ] {
        set_member(role, finance_granted).await;
        let (status, _) = post(&router, "/api/finance/books", &member, new_book()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{role} {finance_granted}");
    }
    let (status, _) = post(&router, "/api/finance/books", &owner, new_book()).await;
    assert_eq!(status, StatusCode::CREATED);

    set_member("broker", true).await;
    let books = async |cookies: &str| get_as(&router, cookies, "/api/finance/books").await;
    assert_eq!(books(&member).await.1["data"], json!([]));
    let book = books(&owner).await.1["data"][0]["id"].clone();
    let member_id: Uuid = sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(bia.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let uri = format!("/api/finance/books/{}", book.as_str().unwrap());
    let body = json!({ "version": 1, "name": "Empresa", "member_ids": [member_id] });
    send(&router, "PUT", &uri, &owner, body).await;
    assert_eq!(books(&member).await.1["data"][0]["id"], book);

    set_member("broker", false).await;
    assert_eq!(books(&member).await.0, StatusCode::FORBIDDEN);
    let returns = format!("/api/finance/books?member_id={member_id}");
    let (_, returning) = get_as(&router, &owner, &returns).await;
    assert_eq!(returning["data"][0]["id"], book);
    assert_eq!(returning["data"][0]["member_ids"], json!([]));
    set_member("broker", true).await;
    assert_eq!(books(&member).await.1["data"][0]["id"], book);

    sqlx::query("UPDATE auth.members SET id = $1 WHERE id = $2")
        .bind(Uuid::now_v7())
        .bind(member_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(books(&member).await.1["data"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn finance_members_are_the_ones_with_finance_access_in_the_workspace(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let context = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let members = AuthFinanceMembers(context);
    sqlx::query("UPDATE auth.members SET workspace_id = $1, role = 'broker' WHERE user_id = $2")
        .bind(ana.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();

    for (role, finance_granted, expected) in [
        ("admin", false, false),
        ("admin", true, true),
        ("broker", false, false),
        ("broker", true, true),
        ("finance", false, true),
        ("assistant", false, false),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1, finance_granted = $2 WHERE user_id = $3")
            .bind(role)
            .bind(finance_granted)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let listed = members.list(ana.workspace_id).await.unwrap();
        let owner = listed.iter().find(|member| member.is_owner).unwrap();
        assert_eq!(owner.user_id, ana.user_id);
        let found = listed.iter().find(|member| member.user_id == bia.user_id);
        assert_eq!(found.is_some(), expected, "{role} {finance_granted}");
        assert!(found.is_none_or(|member| !member.is_owner));
    }
    assert!(members.list(bia.workspace_id).await.unwrap().is_empty());

    sqlx::query("UPDATE auth.members SET role = 'finance', finance_granted = false, deleted_at = now() WHERE user_id = $1")
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(members.list(ana.workspace_id).await.unwrap().len(), 1);
}

async fn call(
    router: &Router,
    cookies: &str,
    method: &str,
    uri: &str,
    body: Value,
) -> (u16, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("sec-fetch-site", "same-origin")
        .header("cookie", cookies)
        .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    if bytes.is_empty() || bytes.starts_with(b"PK") {
        return (status, Value::Null);
    }
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[sqlx::test(migrations = false)]
async fn a_card_goes_through_the_board_and_its_texts_reach_neither_outbox_nor_audit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let owner = Person::ana(&pool).await;
    let ana = owner.sign_in(&router).await;
    let member_id: Uuid = sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(owner.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let ana = ana.as_str();
    let api =
        async |method: &str, uri: &str, body: Value| call(&router, ana, method, uri, body).await;

    let (status, stage) = api("POST", "/api/stages", json!({ "name": "Vistoria" })).await;
    assert_eq!(status, 201);
    let stage_id = stage["data"]["id"].as_str().unwrap();
    let uri = format!("/api/stages/{stage_id}");
    assert_eq!(api("PATCH", &uri, json!({ "name": "Laudo" })).await.0, 200);

    let quick = json!({ "name": "Cliente Secreto", "whatsapp": "62900000009" });
    let (status, created) = api("POST", "/api/deals", quick).await;
    assert_eq!(status, 201, "{created}");
    let deal_id = created["data"]["id"].as_str().unwrap();
    let uri = format!("/api/deals/{deal_id}");
    let place = format!("{uri}/place");
    let to_stage = json!({ "version": 1, "stage_id": stage_id, "place": "first" });
    let (status, moved) = api("POST", &place, to_stage.clone()).await;
    assert_eq!((status, &moved["data"]["version"]), (200, &json!(2)));
    let (status, stale) = api("POST", &place, to_stage).await;
    assert_eq!((status, &stale["error"]["code"]), (409, &json!("conflict")));

    let removal = api("DELETE", &format!("/api/stages/{stage_id}"), json!({})).await;
    assert_eq!(removal.0, 409);
    assert_eq!(removal.1["error"]["code"], "refused");
    assert_eq!(
        removal.1["error"]["message"],
        "Esta etapa tem 1 negócio. Mova-o para outra etapa antes de remover."
    );

    let edit = json!({
        "version": 2,
        "property_title": "Imóvel Secreto",
        "description": "Descrição Secreta",
        "value_cents": 35_000_000,
        "due_on": "2020-01-31",
        "assignee_ids": [member_id],
    });
    assert_eq!(api("PATCH", &uri, edit).await.0, 200);
    let (_, deal) = api("GET", &uri, json!({})).await;
    let deal = &deal["data"];
    assert_eq!(deal["version"], 3);
    assert_eq!(deal["parties"][0]["name"], "Cliente Secreto");
    assert_eq!(deal["parties"][0]["is_main"], true);
    assert_eq!(deal["parties"][0]["role"], "buyer");
    assert_eq!(
        deal["assignees"],
        json!([{ "id": member_id, "name": "Pessoa Inventada" }])
    );
    assert_eq!(deal["due_on"], "2020-01-31");
    assert_eq!(deal["is_late"], true);
    let lead = &deal["leads"][0];
    assert_eq!(lead["intent"], "buy");
    let lead_uri = format!("/api/leads/{}", lead["id"].as_str().unwrap());
    let edit = json!({ "version": 1, "source": "ad", "message": "Mensagem Secreta" });
    let (status, lead) = api("PATCH", &lead_uri, edit).await;
    assert_eq!((status, &lead["data"]["version"]), (200, &json!(2)));
    let site = json!({ "version": 2, "source": "site" });
    let (status, refused) = api("PATCH", &lead_uri, site).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("source"))
    );

    for query in [
        "",
        "?assignee=me",
        &format!("?assignee={member_id}"),
        "?source=ad&customer=secreto&property=imovel",
    ] {
        let (status, board) = api("GET", &format!("/api/deals/board{query}"), json!({})).await;
        assert_eq!(status, 200, "{board}");
        assert_eq!(board["data"].as_array().unwrap().len(), 8);
        assert_eq!(board["data"][5]["stage"]["name"], "Laudo");
        assert_eq!(board["data"][5]["total"], 1);
        assert_eq!(board["data"][5]["deals"][0]["id"], deal_id);
        assert_eq!(board["data"][5]["deals"][0]["due_on"], "2020-01-31");
    }
    for (query, total) in [
        ("?assignee=nobody", 0),
        ("?source=none", 0),
        ("?stopped=true&sort=longest_stopped", 0),
        ("?new_leads=true&sort=longest_waiting", 0),
        ("?sort=highest_value&per_page=1", 1),
    ] {
        let (status, list) = api("GET", &format!("/api/deals{query}"), json!({})).await;
        assert_eq!((status, &list["meta"]["total"]), (200, &json!(total)));
    }
    for (query, field) in [
        ("assignee=x", "assignee"),
        ("source=x", "source"),
        ("sort=x", "sort"),
        ("page=0", "page"),
    ] {
        let (status, body) = api("GET", &format!("/api/deals?{query}"), json!({})).await;
        assert_eq!((status, &body["error"]["field"]), (422, &json!(field)));
    }
    assert_eq!(api("DELETE", &uri, json!({})).await.0, 200);
    assert_eq!(api("GET", &uri, json!({})).await.0, 404);
    assert_eq!(
        api("PATCH", &lead_uri, json!({ "version": 2 })).await.0,
        404
    );

    dispatch_all(&app).await;
    let stored: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(payload::text, ' ') FROM kernel.outbox) || \
         (SELECT string_agg(changes::text, ' ') FROM audit.records WHERE entity IN ('contact', 'deal', 'lead', 'stage'))",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stored.contains("Laudo"));
    assert!(!stored.contains("Secret") && !stored.contains("62900000009"));
    let seen = json!([deal, api("GET", "/api/deals/board", json!({})).await.1]).to_string();
    assert!(!seen.contains(owner.email) && !seen.contains("+5562900000001"));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_role_reaches_only_its_part_of_the_board_and_never_another_workspace(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let bia = Person::bia(&pool, "owner").await;
    let bia_session = bia.sign_in(&router).await;
    let card = json!({ "name": "Cliente Inventado", "whatsapp": "62900000009" });
    let (_, created) = call(&router, &ana, "POST", "/api/deals", card.clone()).await;
    let deal_id = created["data"]["id"].as_str().unwrap();
    let novo = created["data"]["stage_id"].clone();
    let deal = format!("/api/deals/{deal_id}");
    let place = format!("{deal}/place");
    let (_, opened) = call(&router, &ana, "GET", &deal, json!({})).await;
    let contact_id = opened["data"]["parties"][0]["contact_id"].clone();
    let foreign_member = opened["data"]["assignees"][0]["id"].clone();
    let lead = format!(
        "/api/leads/{}",
        opened["data"]["leads"][0]["id"].as_str().unwrap()
    );
    let stage = format!("/api/stages/{}", {
        let (_, stages) = call(&router, &ana, "GET", "/api/stages", json!({})).await;
        stages["data"][1]["id"].as_str().unwrap().to_string()
    });

    let (_, own) = call(&router, &bia_session, "POST", "/api/deals", card.clone()).await;
    let own_deal = format!("/api/deals/{}", own["data"]["id"].as_str().unwrap());
    let own_stage = own["data"]["stage_id"].clone();
    for (method, uri, body, expected) in [
        ("GET", deal.clone(), json!({}), 404),
        ("PATCH", deal.clone(), json!({ "version": 1 }), 404),
        ("DELETE", deal.clone(), json!({}), 404),
        ("PATCH", lead.clone(), json!({ "version": 1 }), 404),
        ("PATCH", stage.clone(), json!({ "name": "Outra" }), 404),
        ("DELETE", stage.clone(), json!({}), 404),
        (
            "POST",
            place.clone(),
            json!({ "version": 1, "stage_id": own_stage, "place": "first" }),
            404,
        ),
        (
            "POST",
            format!("{own_deal}/place"),
            json!({ "version": 1, "stage_id": novo, "place": "first" }),
            422,
        ),
        (
            "POST",
            format!("{own_deal}/place"),
            json!({ "version": 1, "stage_id": own_stage, "place": "after", "after_deal_id": deal_id }),
            409,
        ),
        (
            "POST",
            "/api/deals".into(),
            json!({ "contact_id": contact_id }),
            422,
        ),
        (
            "PATCH",
            own_deal.clone(),
            json!({ "version": 1, "parties": [{ "contact_id": contact_id, "role": "buyer" }] }),
            422,
        ),
        (
            "PATCH",
            own_deal.clone(),
            json!({ "version": 1, "assignee_ids": [foreign_member] }),
            422,
        ),
        (
            "PUT",
            "/api/stages/order".into(),
            json!({ "stage_ids": [stage.rsplit('/').next().unwrap()] }),
            409,
        ),
    ] {
        let (status, answer) = call(&router, &bia_session, method, &uri, body).await;
        assert_eq!(status, expected, "{method} {uri}: {answer}");
    }
    let (_, list) = call(&router, &bia_session, "GET", "/api/deals", json!({})).await;
    assert_eq!(list["meta"]["total"], 1);
    let (_, unchanged) = call(&router, &bia_session, "GET", &own_deal, json!({})).await;
    assert_eq!(unchanged["data"]["version"], 1);

    for (role, reads, writes, manages) in [
        ("owner", 200, 201, 201),
        ("admin", 200, 201, 201),
        ("broker", 200, 201, 403),
        ("assistant", 200, 201, 403),
        ("finance", 403, 403, 403),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        for uri in ["/api/deals", "/api/deals/board", own_deal.as_str()] {
            let (status, _) = call(&router, &bia_session, "GET", uri, json!({})).await;
            assert_eq!(status, reads, "{role} {uri}");
        }
        let (status, _) = call(&router, &bia_session, "POST", "/api/deals", card.clone()).await;
        assert_eq!(status, writes, "{role}");
        let name = json!({ "name": format!("Etapa {role}") });
        let (status, _) = call(&router, &bia_session, "POST", "/api/stages", name).await;
        assert_eq!(status, manages, "{role}");
    }
}

#[sqlx::test(migrations = false)]
async fn follow_ups_of_who_left_go_to_the_owner_without_any_contact_data_of_members(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let bia_id = Uuid::now_v7();
    sqlx::query(
        "UPDATE auth.members SET id = $1, workspace_id = $2, role = 'assistant' WHERE user_id = $3",
    )
    .bind(bia_id)
    .bind(ana.workspace_id)
    .bind(bia.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let contact_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, first_contact_on, \
         legal_basis, version, created_at, updated_at) \
         VALUES ($1, $2, 'person', 'Cliente Inventado', '+5562900000009', '{}', now(), 'pre_contract', 1, now(), now())",
    )
    .bind(contact_id)
    .bind(ana.workspace_id)
    .execute(&pool)
    .await
    .unwrap();
    let assistant = bia.sign_in(&router).await;
    let owner = ana.sign_in(&router).await;
    let follow_up = json!({
        "action": "Ligar", "due_on": "2026-12-30", "assignee_id": bia_id, "contact_id": contact_id,
    });
    let (created, _) = post(&router, "/api/follow-ups", &assistant, follow_up.clone()).await;
    assert_eq!(created, StatusCode::CREATED);
    let call = json!({
        "contact_id": contact_id, "kind": "call", "occurred_at": "2026-12-01T12:00:00-03:00",
    });
    let (created, _) = post(&router, "/api/activities", &assistant, call.clone()).await;
    assert_eq!(created, StatusCode::CREATED);
    let nobody = "/api/follow-ups?assignee=nobody";
    let (denied, _) = get_as(&router, &assistant, nobody).await;
    assert_eq!(denied, StatusCode::FORBIDDEN);
    assert_eq!(get_as(&router, &owner, nobody).await.1["meta"]["total"], 0);

    sqlx::query("UPDATE auth.members SET role = 'finance' WHERE id = $1")
        .bind(bia_id)
        .execute(&pool)
        .await
        .unwrap();
    let timeline = format!("/api/contacts/{contact_id}/timeline");
    for uri in ["/api/follow-ups", &timeline] {
        let (denied, _) = get_as(&router, &assistant, uri).await;
        assert_eq!(denied, StatusCode::FORBIDDEN, "{uri}");
    }
    for (uri, body) in [("/api/follow-ups", &follow_up), ("/api/activities", &call)] {
        let (denied, _) = post(&router, uri, &assistant, body.clone()).await;
        assert_eq!(denied, StatusCode::FORBIDDEN, "{uri}");
    }

    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE id = $1")
        .bind(bia_id)
        .execute(&pool)
        .await
        .unwrap();
    let (_, mut left) = get_as(&router, &owner, nobody).await;
    assert_eq!(left["meta"]["total"], 1);
    assert_eq!(left["data"][0]["assignee"], Value::Null);
    let (refused, _) = post(&router, "/api/follow-ups", &owner, follow_up).await;
    assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, entries) = get_as(&router, &owner, &timeline).await;
    assert_eq!(entries["data"][0]["author"], "Pessoa Inventada");
    assert_eq!(entries["data"][0]["can_edit"], true);
    // The number of the customer goes to who sees the customer, and nothing of the member goes.
    let of_customer = left["data"][0]["contact"]["whatsapp"].take();
    assert_eq!(of_customer, "+5562900000009");
    for answer in [left, entries] {
        let answer = answer.to_string();
        assert!(!answer.contains("@example.com") && !answer.contains("+5562"));
    }
}

#[sqlx::test(migrations = false)]
async fn a_closing_reaches_finance_and_each_role_reaches_only_its_part(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let owner = Person::ana(&pool).await;
    let session = owner.sign_in(&router).await;
    let api = async |method: &str, uri: &str, body: Value| {
        call(&router, &session, method, uri, body).await
    };
    let person = json!({
        "name": "Cliente Inventado",
        "whatsapp": "62900000009",
        "document": { "type": "cpf", "value": "52998224725" },
        "rg": "1234567",
        "zip_code": "74000000",
        "street": "Rua das Flores",
        "number": "10",
        "district": "Centro",
        "city": "Goiânia",
        "state": "GO",
    });
    let (_, contact) = api("POST", "/api/contacts", person).await;
    let (_, stages) = api("GET", "/api/stages", json!({})).await;
    let open_stage = stages["data"][1]["id"].clone();

    for (role, closes) in [
        ("owner", true),
        ("admin", true),
        ("broker", true),
        ("assistant", false),
        ("finance", false),
    ] {
        let card = json!({ "contact_id": contact["data"]["id"] });
        sqlx::query("UPDATE auth.members SET role = 'owner' WHERE user_id = $1")
            .bind(owner.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let (_, created) = api("POST", "/api/deals", card).await;
        let uri = format!("/api/deals/{}", created["data"]["id"].as_str().unwrap());
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(owner.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let expected = if closes { 200 } else { 403 };
        let close = json!({
            "version": 1,
            "property_title": "Casa Inventada",
            "sale_value_cents": 35_000_000,
            "fee": { "amount_cents": 910_000 },
            "closed_on": "2026-12-20",
        });
        let (status, answer) = api("POST", &format!("{uri}/close"), close).await;
        assert_eq!(status, expected, "{role}: {answer}");
        let (status, _) = api("DELETE", &uri, json!({})).await;
        let removal = match role {
            "finance" => 403,
            "assistant" => 200,
            _ => 409,
        };
        assert_eq!(status, removal, "{role}");
        let reopen = json!({ "version": 2, "stage_id": open_stage, "reason": "Engano" });
        let (status, _) = api("POST", &format!("{uri}/reopen"), reopen).await;
        assert_eq!(status, expected, "{role}");
        let lose = json!({ "version": 3, "reason": "gave_up" });
        let (status, _) = api("POST", &format!("{uri}/lose"), lose).await;
        let loss = match role {
            "finance" => 403,
            "assistant" => 404,
            _ => 200,
        };
        assert_eq!(status, loss, "{role}");
    }

    dispatch_all(&app).await;
    let commissions: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT status, count(*), sum(fee_cents)::bigint FROM finance.commissions \
         WHERE workspace_id = $1 GROUP BY status",
    )
    .bind(owner.workspace_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(commissions, [("reopened".into(), 3, 2_730_000)]);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn two_workers_send_one_charge_email_per_person_per_day_without_amounts(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let other = Person::bia(&pool, "owner").await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let router = router_with(app.clone(), emails.clone(), whatsapp.clone());
    let now = clock::now();
    let yesterday = clock::business_date(now).previous_day().unwrap();
    let member_of = async |person: &Person, workspace_id: Uuid| -> Uuid {
        sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1 AND workspace_id = $2")
            .bind(person.user_id)
            .bind(workspace_id)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let add_charge = async |person: &Person, name: &str, responsible: &Person| {
        let session = person.sign_in(&router).await;
        let book = json!({ "action_id": Uuid::now_v7(), "name": "Empresa", "kind": "business" });
        let (_, book) = call(&router, &session, "POST", "/api/finance/books", book).await;
        let uri = format!(
            "/api/finance/books/{}",
            book["data"]["id"].as_str().unwrap()
        );
        let share = json!({
            "version": book["data"]["version"], "name": "Empresa",
            "member_ids": [member_of(responsible, person.workspace_id).await],
        });
        if responsible.user_id != person.user_id {
            let (status, body) = call(&router, &session, "PUT", &uri, share).await;
            assert_eq!(status, 200, "{body}");
        }
        let (_, catalog) = get_as(&router, &session, &format!("{uri}/catalog")).await;
        let mut categories = catalog["data"]["categories"].as_array().unwrap().iter();
        let category = categories.find(|category| category["group"] == "expense");
        let charge = json!({
            "action_id": Uuid::now_v7(),
            "name": name,
            "payment_method": "pix",
            "amount": 987_654,
            "frequency": "monthly",
            "due_day": yesterday.day(),
            "notice_day": yesterday.day(),
            "category": category.unwrap()["id"],
            "responsible": member_of(responsible, person.workspace_id).await,
            "notify": true,
            "paid_until": yesterday.previous_day().unwrap().to_string(),
        });
        let uri = format!("{uri}/charges");
        let (status, body) = call(&router, &session, "POST", &uri, charge).await;
        assert_eq!(status, 201, "{body}");
    };
    add_charge(&ana, "Aluguel\nda sala", &ana).await;
    add_charge(&other, "Internet", &other).await;
    join_too(&pool, &ana, other.workspace_id).await;
    sqlx::query("UPDATE auth.members SET finance_granted = true WHERE id = $1")
        .bind(member_of(&ana, other.workspace_id).await)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE auth.workspaces SET name = 'Conta da Bia' WHERE id = $1")
        .bind(other.workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    add_charge(&other, "Condomínio", &ana).await;

    let auth = auth_context(app.clone(), emails.clone(), whatsapp);
    let finance = FinanceContext::new(app.clone(), Arc::new(AuthFinanceMembers(auth)));
    let worker = || {
        let mailer = EmailChargeMailer {
            pool: app.clone(),
            email_gateway: emails.clone(),
            web_url: "https://imobflix.example".into(),
        };
        finance::charge_notices(&finance, Arc::new(mailer))
    };
    let evening = clock::next_business_day_start(now) - Duration::from_secs(60);
    let workers = [worker(), worker()];
    let run = async |worker: &finance::SendChargeNoticesUseCase| {
        for workspace_id in worker.workspaces().await.unwrap() {
            let request = finance::SendChargeNoticesRequest {
                workspace_id,
                now: evening,
            };
            worker.handle(request).await.unwrap();
        }
    };
    tokio::join!(run(&workers[0]), run(&workers[1]));
    run(&workers[0]).await;
    workers[0].clean_up(evening).await.unwrap();

    let mut sent = emails.sent();
    sent.sort_by(|a, b| (&a.to, &a.text).cmp(&(&b.to, &b.text)));
    let recipients: Vec<&str> = sent.iter().map(|email| email.to.as_str()).collect();
    assert_eq!(recipients, [ana.email, ana.email, other.email]);
    let in_bia = &sent[0].text;
    assert!(
        in_bia.contains("na conta Conta da Bia. O Imobflix não está cobrando você"),
        "{in_bia}"
    );
    assert!(in_bia.contains("- Condomínio: "), "{in_bia}");
    assert!(in_bia.contains(&format!("?conta={}\n", other.workspace_id)));
    for hidden in ["Aluguel", "Internet", &ana.workspace_id.to_string()] {
        assert!(!in_bia.contains(hidden), "{in_bia}");
    }
    let text = &sent[1].text;
    let due_date = format!(
        "{:02}/{:02}/{}",
        yesterday.day(),
        u8::from(yesterday.month()),
        yesterday.year()
    );
    let line = format!("- Aluguel da sala: venceu em {due_date} (atrasada)\n");
    assert!(text.contains(&line), "{text}");
    let link = "https://imobflix.example/financeiro/avisos?conta=";
    assert!(text.contains(&format!("{link}{}\n", ana.workspace_id)));
    assert!(text.contains("na conta Imobiliária Inventada. O Imobflix não está cobrando você"));
    assert!(!text.contains(&other.workspace_id.to_string()));
    assert!(!text.contains("Internet") && !text.contains("Condomínio"));
    // The id in the link may have the same digits.
    let text = text.replace(&ana.workspace_id.to_string(), "");
    for amount in ["987654", "9.876", "9876", "R$"] {
        assert!(!text.contains(amount), "{text}");
    }

    // Ana closes their own account: nobody hears about it, and the charge in the one of Bia goes to Bia.
    sqlx::query("UPDATE auth.users SET deleted_at = now() WHERE id = $1")
        .bind(ana.user_id)
        .execute(&pool)
        .await
        .unwrap();
    for workspace_id in workers[0].workspaces().await.unwrap() {
        let request = finance::SendChargeNoticesRequest {
            workspace_id,
            now: evening + Duration::from_secs(24 * 60 * 60),
        };
        workers[0].handle(request).await.unwrap();
    }
    let sent = emails.sent();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[3].to, other.email);
    for charge in ["- Internet: ", "- Condomínio: "] {
        assert!(sent[3].text.contains(charge), "{}", sent[3].text);
    }
    app.close().await;
}
