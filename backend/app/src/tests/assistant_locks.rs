use std::collections::BTreeSet;

use axum::Extension;
use shared_kernel::SignedInUser;
use time::Duration as Days;

use super::rental_fees::{rental_with_months, through_the_broker};
use super::*;
use crate::channel_routes;

const READS_SENT_AS_WRITES: [&str; 3] = [
    "POST /api/contacts/matches",
    "POST /api/contacts/searches",
    "POST /api/properties/searches",
];
pub(super) const ONLY_THE_ROUTE_LOCK: [&str; 25] = [
    "PUT /api/active-workspace",
    "PUT /api/contact-changes/email",
    "PUT /api/contact-changes/phone",
    "POST /api/contact-changes/{channel}/codes",
    "POST /api/contact-changes/{channel}/confirm",
    "POST /api/departures/{id}/customers/search",
    "POST /api/departures/{id}/customers/{contact_id}/requests",
    "POST /api/departures/{id}/deals/{deal_id}/commission-answer",
    "POST /api/departures/{id}/deals/{deal_id}/contest",
    "POST /api/departures/{id}/requests/{request_id}/answer",
    "PUT /api/marketing-consent",
    "POST /api/me/data-copy",
    "PUT /api/me/push-device",
    "DELETE /api/me/push-device",
    "PUT /api/me/morning-email",
    "POST /api/me/terms-acceptances",
    "POST /api/me/terms-notices",
    "POST /api/opened-invitation/accept",
    "PUT /api/password",
    "DELETE /api/sessions",
    "DELETE /api/sessions/{id}",
    "POST /api/two-factor",
    "POST /api/two-factor/confirm",
    "POST /api/two-factor/disable",
    "POST /api/workspaces",
];
const WITHOUT_ANY_PERSON: [&str; 12] = [
    "POST /api/opened-invitation",
    "DELETE /api/opened-invitation",
    "POST /api/password-recoveries",
    "POST /api/password-resets",
    "POST /api/public/lead-forms/{key}/leads",
    "POST /api/public/sites/{address}/leads",
    "POST /api/sessions/refresh",
    "POST /api/sign-in",
    "POST /api/sign-in/second-step",
    "POST /api/sign-out",
    "POST /api/sign-ups",
    "PUT /api/sign-ups/current/phone",
];

pub(super) fn operations() -> Vec<(String, String)> {
    let doc = contract();
    let mut found = Vec::new();
    for (path, operations) in doc["paths"].as_object().unwrap() {
        // Beside the rest of the API, with a gate of its own: `platform_team`.
        if path.starts_with("/api/platform") {
            continue;
        }
        for method in operations.as_object().unwrap().keys() {
            if ["get", "post", "put", "patch", "delete"].contains(&method.as_str()) {
                found.push((method.to_uppercase(), path.clone()));
            }
        }
    }
    assert!(found.len() > 180, "{}", found.len());
    found
}

pub(super) fn of_properties(path: &str) -> bool {
    [
        "/api/properties",
        "/api/developments",
        "/api/developers",
        "/api/followed-deals",
        "/api/photo-logo",
    ]
    .iter()
    .any(|prefix| path.starts_with(prefix))
}

pub(super) fn with_ids(path: &str) -> String {
    let id = Uuid::now_v7().to_string();
    let part = |part: &str| match part {
        "{channel}" if path.contains("/ad-texts/") => "portal".into(),
        "{channel}" => "email".into(),
        "{year}" => "2026".into(),
        "{month}" => "2027-01".into(),
        "{closing_on}" | "{date}" => "2026-01-10".into(),
        part if part.starts_with('{') => id.clone(),
        part => part.to_string(),
    };
    path.split('/').map(part).collect::<Vec<_>>().join("/")
}

pub(super) fn contexts(pool: &PgPool) -> (AuthContext, CustomersContext) {
    let auth = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let customers = customers_context(pool, &auth);
    (auth, customers)
}

fn without_the_route_lock(pool: &PgPool, actor: Actor) -> Router {
    let (auth, mut customers) = contexts(pool);
    // Off, answering a proposal is refused before anybody looks at who asks.
    customers.proposals_enabled = true;
    let configured = sites::configured(pool, [actor.workspace_id()]);
    let api = http::routes_without_the_lock(pool.clone(), &auth, customers, configured, roomy());
    Router::new()
        .nest("/api", api)
        .layer(Extension(actor))
        .layer(middleware::from_fn_with_state(
            auth,
            auth::resolve_client_ip,
        ))
}

async fn without_the_route_lock_as(pool: &PgPool, person: &Person) -> Router {
    let (auth, _) = contexts(pool);
    let user = session_of(pool, person.user_id).await;
    let actor = auth.assistant_actor(&user, person.workspace_id).await;
    without_the_route_lock(pool, actor.unwrap()).layer(Extension(user))
}

pub(super) async fn session_of(pool: &PgPool, user_id: Uuid) -> SignedInUser {
    let session_id = sqlx::query_scalar(
        "SELECT id FROM auth.sessions WHERE user_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();
    SignedInUser {
        user_id,
        session_id,
    }
}

pub(super) async fn stored(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "SELECT string_agg(table_name || md5(query_to_xml(format( \
         'SELECT t::text FROM %I.%I t ORDER BY 1', table_schema, table_name), true, false, '')::text), ',' \
         ORDER BY table_schema, table_name) FROM information_schema.tables \
         WHERE table_schema IN ('kernel', 'audit', 'auth', 'billing', 'customers', 'finance', 'assistant', 'dashboards', 'properties', 'sites', 'catalogue') \
         AND table_type = 'BASE TABLE' AND table_name <> '_sqlx_migrations'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

pub(super) async fn turn_personal_books(pool: &PgPool, user_id: Uuid, enabled: bool) {
    let turned = sqlx::query(
        "INSERT INTO assistant.personal_book_choices (id, workspace_id, member_id, enabled, chosen_at) \
         SELECT $1, workspace_id, id, $3, clock_timestamp() FROM auth.members WHERE user_id = $2",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(enabled)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(turned.rows_affected(), 1);
}

struct Scene {
    pool: PgPool,
    web: Router,
    session: String,
    chat: Router,
    ana: Person,
    personal_book: Option<String>,
    tried: BTreeSet<String>,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await.unwrap();
        let web = router(pool.clone());
        let ana = Person::ana(pool).await;
        let session = ana.sign_in(&web).await;
        Self {
            pool: pool.clone(),
            chat: without_the_route_lock_as(pool, &ana).await,
            ana,
            web,
            session,
            personal_book: None,
            tried: BTreeSet::new(),
        }
    }

    async fn refused(&self, method: &str, uri: &str, body: &Value) {
        let request = format!("{uri} {body}");
        let names_the_personal_book = self
            .personal_book
            .as_ref()
            .is_some_and(|book| request.contains(book));
        // Off, the book would be 404: with 403, nothing was read before the refusal.
        for personal_is_on in &[false, true][usize::from(!names_the_personal_book)..] {
            turn_personal_books(&self.pool, self.ana.user_id, *personal_is_on).await;
            let before = stored(&self.pool).await;
            let (status, answer) = call(&self.chat, "", method, uri, body.clone()).await;
            assert_eq!(status, 403, "the chat: {method} {uri} {answer}");
            assert_eq!(before, stored(&self.pool).await, "{method} {uri}");
        }
    }

    async fn only_the_owner(&mut self, route: &str, uri: &str, body: Value) -> Value {
        let method = route.split(' ').next().unwrap();
        let uri = format!("/api/finance{uri}");
        self.refused(method, &uri, &body).await;
        let (status, answer) = call(&self.web, &self.session, method, &uri, body).await;
        assert!((200..300).contains(&status), "the owner: {route} {answer}");
        self.tried.insert(route.replace(' ', " /api/finance"));
        answer["data"].clone()
    }

    async fn get(&self, uri: &str) -> Value {
        let uri = format!("/api/finance{uri}");
        let (status, answer) = get_as(&self.web, &self.session, &uri).await;
        assert_eq!(status, StatusCode::OK, "{uri} {answer}");
        answer["data"].clone()
    }
}

fn id(record: &Value) -> &str {
    record["id"].as_str().unwrap()
}

fn with(body: &Value, changes: Value) -> Value {
    let mut body = body.clone();
    let fields = body.as_object_mut().unwrap();
    fields.extend(changes.as_object().unwrap().clone());
    body
}

#[sqlx::test(migrations = false)]
async fn every_route_is_closed_to_a_channel_that_is_not_the_web(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = bare_router(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let ana = Person::ana(&pool).await;
    let all = ["customer:read", "customer:read_all", "finance:access"];
    let before = stored(&pool).await;
    for channel in [Channel::Assistant, Channel::Mcp, Channel::Extension] {
        let permissions = all.map(str::to_string).to_vec();
        let actor = Actor::new(ana.user_id, ana.workspace_id, permissions, channel);
        // `auth::protect` refuses first in `router`; the lock is proved in what it wraps.
        for (router, open) in [
            (&router, &[][..]),
            (&assistant_reading::api(&pool), channel_routes::OPEN),
        ] {
            let closed = router.clone().layer(Extension(actor.clone()));
            let hidden = [("GET".to_string(), "/api/openapi.json".to_string())];
            for (method, path) in operations().into_iter().chain(hidden) {
                if open.contains(&(method.as_str(), path.as_str())) {
                    continue;
                }
                let answer = call(&closed, "", &method, &with_ids(&path), json!({})).await;
                assert_eq!(answer.0, 403, "{channel:?} {method} {path} {}", answer.1);
                assert_eq!(answer.1["error"]["code"], "forbidden");
            }
        }
    }
    assert_eq!(before, stored(&pool).await);
}

#[test]
fn the_open_routes_only_read() {
    for (method, path) in channel_routes::OPEN {
        assert!(
            *method == "GET" || (*method, *path) == ("POST", "/api/contacts/searches"),
            "{method} {path}"
        );
    }
}

#[tokio::test]
async fn an_open_route_is_open_only_for_its_method() {
    let open = &[("GET", "/api/probe/{id}")];
    let probe = axum::routing::get(async || "ok").post(async || "ok");
    let api = Router::new()
        .route("/probe/{id}", probe.clone())
        .route("/probe/other", probe);
    let api = Router::new().nest("/api", channel_routes::close(api, open));
    for (channel, expected) in [
        (Channel::Web, [200, 200, 200]),
        (Channel::Assistant, [200, 403, 403]),
        (Channel::Mcp, [200, 403, 403]),
    ] {
        let actor = Actor::new(Uuid::now_v7(), Uuid::now_v7(), vec![], channel);
        let router = api.clone().layer(Extension(actor));
        for ((method, uri), expected) in [
            ("GET", "/api/probe/1"),
            ("POST", "/api/probe/1"),
            ("GET", "/api/probe/other"),
        ]
        .into_iter()
        .zip(expected)
        {
            let request = Request::builder().method(method).uri(uri);
            let request = request.body(Body::empty()).unwrap();
            let status = router.clone().oneshot(request).await.unwrap().status();
            assert_eq!(status.as_u16(), expected, "{channel:?} {method} {uri}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn without_the_route_lock_no_write_outside_finance_accepts_the_chat(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    refuses_every_write_outside_finance(&pool, &scene.ana, false).await;
}

// An individual account is refused in the routes of an agency before anybody looks at the channel.
#[sqlx::test(migrations = false)]
async fn without_the_route_lock_no_write_accepts_the_chat_in_an_agency(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let (workspace_id, [ana, bia, _]) = customer_ownership::agency(&pool).await;
    sqlx::query("UPDATE auth.workspaces SET hold_days = 90 WHERE id = $1")
        .bind(workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    for person in [ana, bia] {
        person.sign_in(&web).await;
        refuses_every_write_outside_finance(&pool, &person, true).await;
    }
}

async fn refuses_every_write_outside_finance(pool: &PgPool, person: &Person, is_agency: bool) {
    let with_a_session = without_the_route_lock_as(pool, person).await;
    let id = Uuid::now_v7();
    let bodies = [
        (
            "activities",
            json!({ "kind": "note", "text": "Nota", "occurred_at": "2026-01-10T12:00:00Z", "version": 1, "contact_id": id }),
        ),
        (
            "follow-ups",
            json!({ "action": "Ligar", "contact_id": id, "due_on": "2026-01-10" }),
        ),
        ("anonymize", json!({ "name": "Cliente Inventado" })),
        ("erasure-items", json!({ "current_password": "Senha" })),
        ("assignee", json!({ "assignee_id": id, "version": 1 })),
        (
            "merge",
            json!({ "other_id": id, "other_version": 1, "version": 1 }),
        ),
        (
            "merge-comparison",
            json!({ "other_id": id, "other_version": 1, "version": 1 }),
        ),
        ("ownership-review", json!({ "is_repeated": false })),
        ("restore-data", json!({ "block": "rg", "version": 1 })),
        ("remove", json!({ "reason": "Engano", "version": 1 })),
        ("validity", json!({ "is_valid": true, "version": 1 })),
        ("referral", json!({ "referrer_id": id })),
        (
            "property-search",
            json!({ "search": { "districts": [], "categories": [] } }),
        ),
        (
            "ad-texts",
            json!({ "source_hash": "x", "text": "Texto", "version": 1 }),
        ),
        ("reveals", json!({ "field": "document" })),
        ("checklist", json!({ "text": "Item", "version": 1 })),
        ("lose", json!({ "reason": "gave_up", "version": 1 })),
        (
            "place",
            json!({ "place": "first", "stage_id": id, "version": 1 }),
        ),
        (
            "reopen",
            json!({ "reason": "Engano", "stage_id": id, "version": 1 }),
        ),
        (
            "lead-forms",
            json!({ "consent_text": "Texto", "intent": "buy", "name": "Site", "sites": ["https://example.com"], "version": 1 }),
        ),
        (
            "order",
            json!({ "stage_ids": [id], "photo_ids": [id], "version": 1 }),
        ),
        (
            "contest",
            json!({ "is_attached": false, "reason": "Motivo" }),
        ),
        (
            "closing-answer",
            json!({ "closing_ids": [id], "keeps_data": true }),
        ),
        (
            "dashboards",
            json!({ "name": "Painel", "cards": [], "version": 1 }),
        ),
        ("dashboard-numbers", json!({ "cards": [] })),
        ("commission", json!({ "commission": { "amount_cents": 1 } })),
        ("contest-answer", json!({ "answer": "refused" })),
        (
            "broker-requests",
            json!({ "answer": "done", "saw_held": false }),
        ),
        ("search", json!({ "number": "52998224725" })),
        (
            "requests",
            json!({ "kind": "correction", "note": "Telefone" }),
        ),
        ("seen", json!({ "ids": [id] })),
        (
            "acceptances",
            json!({ "accepted": true, "hold_days": 90, "text_version": 1 }),
        ),
        ("agency-rule", json!({ "hold_days": 90 })),
        (
            "start",
            json!({ "version": "1", "current_password": "Senha" }),
        ),
        ("labels", json!({ "color": "red", "name": "Vip" })),
        (
            "contract-templates",
            json!({ "action_id": id, "kind": "contract", "name": "Venda", "text": "{valor}", "version": 1 }),
        ),
        ("owners", json!({ "contact_ids": [id], "version": 1 })),
        ("captor", json!({ "member_id": id, "version": 1 })),
        ("side-requests", json!({ "belongs_to": "captor" })),
        ("ending", json!({ "last_day": "2026-01-10", "version": 1 })),
        (
            "authorizations",
            json!({ "version": 1, "terms": { "purpose": "sale", "signer_ids": [id],
                "given_to": "Corretora", "is_exclusive": false, "starts_on": "2026-01-10",
                "has_no_end": true } }),
        ),
        (
            "properties",
            json!({ "action_id": id, "purpose": "sale", "category": "apartment", "state": "GO",
                "city": "Goiânia", "district": "Centro", "status": "sold", "caption": "Sala",
                "version": 1 }),
        ),
        (
            "contacts",
            json!({ "name": "Cliente Inventado", "whatsapp": "62900000009", "version": 1 }),
        ),
    ];
    let (auth, _) = contexts(pool);
    let user = session_of(pool, person.user_id).await;
    let actor = auth.assistant_actor(&user, person.workspace_id).await;
    let without_a_session = without_the_route_lock(pool, actor.unwrap());
    let choice = json!({ "enabled": true, "text_version": 1 });
    let acceptance = json!({ "text_version": 1 });
    let personal_books = json!({ "enabled": true });
    let dashboard = json!({ "name": "Painel", "cards": [] });
    let proposal = json!({ "action_id": id, "version": 1, "status": "accepted" });
    let mut refused = 0;
    let mut wrong = Vec::new();
    for (method, path) in operations() {
        let route = format!("{method} {path}");
        if method == "GET"
            || path.starts_with("/api/finance")
            || READS_SENT_AS_WRITES.contains(&route.as_str())
            || WITHOUT_ANY_PERSON.contains(&route.as_str())
            || path.starts_with("/api/sign-ups/current/{channel}")
        {
            continue;
        }
        let of_path = |(name, _): &&(&str, Value)| path.split('/').any(|part| part == *name);
        let site = sites::any_body(&path);
        let body = match path.as_str() {
            "/api/assistant" => Some(&choice),
            "/api/assistant/acceptances" => Some(&acceptance),
            "/api/assistant/personal-books" => Some(&personal_books),
            "/api/dashboards" => Some(&dashboard),
            "/api/activities/{id}/answer" => Some(&proposal),
            path if path.starts_with("/api/site") => Some(&site),
            _ => bodies.iter().find(of_path).map(|(_, body)| body),
        };
        let body = body.map_or(json!({ "version": 1 }), Value::clone);
        let before = stored(pool).await;
        let (chat, expected) = match ONLY_THE_ROUTE_LOCK.contains(&route.as_str()) {
            true => (&without_a_session, 401),
            // An agency has no properties and no site, whatever the channel.
            false if is_agency && (of_properties(&path) || path.starts_with("/api/site")) => {
                (&with_a_session, 404)
            }
            false => (&with_a_session, 403),
        };
        let mut uri = with_ids(&path);
        if path == "/api/photo-logo"
            || route.starts_with("DELETE /api/site/")
            || route.starts_with("DELETE /api/properties/{id}/ad-texts/")
        {
            uri += "?version=1";
        }
        let (status, answer) = call(chat, "", &method, &uri, body).await;
        if status != expected || before != stored(pool).await {
            wrong.push(format!("{route} {status} {answer}"));
        }
        refused += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(refused >= 75, "{refused}");
}

#[sqlx::test(migrations = false)]
async fn without_the_route_lock_the_chat_does_not_change_the_profile(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for (step, body) in [
        (
            "identification",
            json!({ "version": 0, "full_name": "Pessoa Inventada" }),
        ),
        (
            "creci",
            json!({ "version": 0, "number": "12345", "state": "GO" }),
        ),
        ("contact", json!({ "version": 0, "city": "Goiânia" })),
        (
            "service-area",
            json!({ "version": 0, "cities": ["Goiânia"] }),
        ),
        (
            "presentation",
            json!({ "version": 0, "presentation": "Texto" }),
        ),
        (
            "bank-details",
            json!({ "version": 0, "bank_name": "Banco Inventado",
                "pix_key": { "type": "email", "value": "ana@example.com" } }),
        ),
    ] {
        let uri = format!("/api/profile/{step}");
        scene.refused("PUT", &uri, &body).await;
        let (status, answer) = call(&scene.web, &scene.session, "PUT", &uri, body).await;
        assert_eq!(status, 200, "the owner: {uri} {answer}");
    }
    for file in ["photo", "creci-card"] {
        for (method, bytes) in [("PUT", &[0xFF, 0xD8, 0xFF, 0xE0][..]), ("DELETE", &[])] {
            let send = async |router: &Router| {
                let request = Request::builder()
                    .method(method)
                    .uri(format!("/api/profile/{file}"))
                    .header("sec-fetch-site", "same-origin")
                    .header("cookie", &scene.session)
                    .body(Body::from(bytes.to_vec()))
                    .unwrap();
                router.clone().oneshot(request).await.unwrap().status()
            };
            let before = stored(&pool).await;
            assert_eq!(send(&scene.chat).await, 403, "the chat: {method} {file}");
            assert_eq!(before, stored(&pool).await, "{method} {file}");
            assert_eq!(send(&scene.web).await, 200, "the owner: {method} {file}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn without_the_route_lock_the_chat_does_not_run_an_agency(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let (_, [ana, bia, _]) = customer_ownership::agency(&pool).await;
    let (owner, broker) = (ana.sign_in(&web).await, bia.sign_in(&web).await);
    let name = "Cliente Inventado";
    let contact = customer_ownership::register(&web, &broker, name, Some("me")).await;
    let review = format!("/api/contacts/{contact}/ownership-review");
    for (person, session, method, uri, body) in [
        (
            &ana,
            &owner,
            "PUT",
            "/api/agency-rule",
            json!({ "hold_days": 90 }),
        ),
        (
            &bia,
            &broker,
            "POST",
            "/api/agency-rule/acceptances",
            json!({ "accepted": true, "hold_days": 90, "text_version": 1 }),
        ),
        (
            &ana,
            &owner,
            "POST",
            &review,
            json!({ "is_repeated": false }),
        ),
        (
            &bia,
            &broker,
            "POST",
            "/api/owner-notices/seen",
            json!({ "ids": [contact] }),
        ),
    ] {
        let chat = without_the_route_lock_as(&pool, person).await;
        let before = stored(&pool).await;
        let (status, answer) = call(&chat, "", method, uri, body.clone()).await;
        assert_eq!(status, 403, "the chat: {method} {uri} {answer}");
        assert_eq!(before, stored(&pool).await, "{method} {uri}");
        let (status, answer) = call(&web, session, method, uri, body).await;
        assert!((200..300).contains(&status), "the person: {uri} {answer}");
    }
}

/// Nothing here exists, so a write that reads anything before the refusal answers 404 or 422, and a new body needs its fields here.
#[sqlx::test(migrations = false)]
async fn without_the_route_lock_the_chat_is_refused_before_a_write_of_finance_reads(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = Uuid::now_v7();
    let day = "2026-01-10";
    let side = json!({
        "book": id, "category": id, "subcategory": null, "account": null, "note": null,
        "description": "Compra", "id": id, "version": 1,
    });
    let body = [
        json!({
            "action_id": id, "version": 1, "name": "Banco", "kind": "business", "member_ids": [],
            "left_out_categories": ["Categoria inventada"], "group": "expense", "limit": 100,
            "closing_day": 10, "due_day": 10,
        }),
        json!({
            "book": id, "category": id, "subcategory": null, "account": id, "card": null,
            "note": null, "description": "Compra", "payment_method": "pix", "amount": 100,
            "status": "settled", "frequency": "yearly", "date": day,
        }),
        json!({
            "year": 2026, "month": 1, "months": 6, "notice_day": 10, "responsible": id,
            "notify": true, "paid_until": null, "is_active": true, "due_date": day,
            "closing_on": day, "total": 100,
        }),
        json!({
            "balance": 100, "monthly_rate": "1.5", "monthly_payment": 100, "installment": 100,
            "total_installments": 48, "paid_installments": 30, "next_due_on": day, "number": 31,
            "value": 100, "valued_on": day,
        }),
        json!({
            "installments": 2, "creci": "12345-F", "creci_state": "GO", "percentage": "40",
            "lines": [], "sender": side, "receiver": side, "expense": side, "entry": side,
            "counterpart": side, "side": side,
        }),
    ]
    .into_iter()
    .fold(json!({}), |body, fields| with(&body, fields));
    let before = stored(&pool).await;
    let mut refused = 0;
    let mut wrong = Vec::new();
    for (method, path) in operations() {
        if method == "GET" || !path.starts_with("/api/finance") {
            continue;
        }
        let body = match path.as_str() {
            path if path.contains("/assets") => with(&body, json!({ "kind": "property" })),
            path if path.ends_with("/partner") => with(&body, json!({ "amount": null })),
            "/api/finance/rental-fees/{id}/review" => {
                with(&body, json!({ "answer": "discarded", "amount": null }))
            }
            path if path.contains("/transfers/") => with(&body, json!({ "version": "1" })),
            path if path.ends_with("/account-moves") => {
                with(&body, json!({ "sender": id, "receiver": Uuid::now_v7() }))
            }
            _ => body.clone(),
        };
        let uri = format!(
            "{}?version=1&year=2026&month=1&account={id}",
            with_ids(&path)
        );
        let (status, answer) = call(&scene.chat, "", &method, &uri, body).await;
        if status != 403 {
            wrong.push(format!("{method} {path} {status} {answer}"));
        }
        refused += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(refused >= 68, "{refused}");
    assert_eq!(before, stored(&pool).await);
}

#[sqlx::test(migrations = false)]
async fn without_the_route_lock_no_write_of_finance_accepts_the_chat(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let workspace_id: Uuid = sqlx::query_scalar("SELECT id FROM auth.workspaces")
        .fetch_one(&pool)
        .await
        .unwrap();
    let member: Uuid = sqlx::query_scalar("SELECT id FROM auth.members")
        .fetch_one(&pool)
        .await
        .unwrap();
    let today = clock::business_date(clock::now());
    let yesterday = (today - Days::DAY).to_string();
    let new_id = || Uuid::now_v7();

    let book = json!({ "action_id": new_id(), "name": "Empresa", "kind": "business" });
    let company = scene.only_the_owner("POST /books", "/books", book).await;
    let book = json!({ "action_id": new_id(), "name": "Pessoal", "kind": "personal" });
    let personal = scene.only_the_owner("POST /books", "/books", book).await;
    let book = json!({ "action_id": new_id(), "name": "Outro", "kind": "business" });
    let other = scene.only_the_owner("POST /books", "/books", book).await;
    let change = json!({ "name": "Outro livro", "member_ids": [], "version": other["version"] });
    let other = format!("/books/{}", id(&other));
    scene
        .only_the_owner("PUT /books/{book_id}", &other, change)
        .await;
    scene
        .only_the_owner("DELETE /books/{book_id}", &other, json!({}))
        .await;

    let book = json!({ "action_id": new_id(), "name": "Filial", "kind": "business" });
    let branch = scene.only_the_owner("POST /books", "/books", book).await;
    let (company, personal) = (id(&company).to_string(), id(&personal).to_string());
    scene.personal_book = Some(personal.clone());
    let of_company = format!("/books/{company}");
    let of_personal = format!("/books/{personal}");
    let branch = id(&branch).to_string();
    let of_branch = format!("/books/{branch}");
    let catalogs = [
        scene.get(&format!("{of_company}/catalog")).await,
        scene.get(&format!("{of_personal}/catalog")).await,
        scene.get(&format!("{of_branch}/catalog")).await,
    ];
    let category = |book: usize, group: &str| {
        let categories = catalogs[book]["categories"].as_array().unwrap().iter();
        let mut found = categories.filter(|category| category["group"] == group);
        found.next().unwrap()["id"].clone()
    };

    for (list, body, change) in [
        (
            "accounts",
            json!({ "name": "Banco" }),
            json!({ "name": "Banco novo" }),
        ),
        (
            "cards",
            json!({ "name": "Cartão", "limit": 1_000_000, "closing_day": 10, "due_day": 20 }),
            json!({ "name": "Cartão novo", "limit": 1_000_000, "closing_day": 10, "due_day": 20 }),
        ),
        (
            "categories",
            json!({ "name": "Categoria inventada", "group": "expense" }),
            json!({ "name": "Categoria nova", "group": "expense" }),
        ),
        (
            "subcategories",
            json!({ "name": "Sub", "category": category(0, "expense") }),
            json!({ "name": "Sub nova", "category": category(0, "expense") }),
        ),
    ] {
        let uri = format!("{of_company}/{list}");
        let route = format!("/books/{{book_id}}/{list}");
        let made = scene
            .only_the_owner(&format!("POST {route}"), &uri, body)
            .await;
        let uri = format!("{uri}/{}", id(&made));
        let change = with(&change, json!({ "version": made["version"] }));
        scene
            .only_the_owner(&format!("PUT {route}/{{id}}"), &uri, change)
            .await;
        scene
            .only_the_owner(&format!("DELETE {route}/{{id}}"), &uri, json!({}))
            .await;
    }
    let account = json!({ "name": "Conta" });
    let uri = format!("{of_company}/accounts");
    let account = scene
        .only_the_owner("POST /books/{book_id}/accounts", &uri, account)
        .await;
    let account = account["id"].clone();
    let card = json!({ "name": "Cartão", "limit": 1_000_000, "closing_day": 10, "due_day": 20 });
    let uri = format!("{of_company}/cards");
    let card = scene
        .only_the_owner("POST /books/{book_id}/cards", &uri, card)
        .await;

    let entry = json!({
        "action_id": new_id(), "date": yesterday, "description": "Compra inventada",
        "category": category(0, "expense"), "payment_method": "pix", "account": account,
        "amount": 10_000, "status": "pending", "frequency": "once",
    });
    let entries = format!("{of_company}/entries");
    let register = "POST /books/{book_id}/entries";
    let made = scene
        .only_the_owner(register, &entries, entry.clone())
        .await[0]
        .clone();
    let uri = format!("{entries}/{}", id(&made));
    let same = json!({
        "version": made["version"], "date": yesterday, "description": "Compra inventada",
        "category": category(0, "expense"), "subcategory": null, "payment_method": "pix",
        "account": account, "card": null, "amount": 10_000, "status": "pending",
        "frequency": "once", "note": null,
    });
    let update = "PUT /books/{book_id}/entries/{id}";
    let made = scene.only_the_owner(update, &uri, same.clone()).await;
    let change = json!({ "version": made["version"], "description": "Outra compra" });
    let made = scene
        .only_the_owner(update, &uri, with(&same, change))
        .await;
    let settle = json!({ "version": made["version"], "date": yesterday });
    let route = "POST /books/{book_id}/entries/{id}/settlement";
    let made = scene
        .only_the_owner(route, &format!("{uri}/settlement"), settle)
        .await;
    let uri = format!("{uri}?version={}", made["version"]);
    scene
        .only_the_owner("DELETE /books/{book_id}/entries/{id}", &uri, json!({}))
        .await;

    let bought = json!({
        "action_id": new_id(), "date": (today - Days::days(100)).to_string(),
        "payment_method": "credit_card", "card": card["id"], "account": null,
    });
    let bought = scene
        .only_the_owner(register, &entries, with(&entry, bought))
        .await[0]
        .clone();
    let place = format!("{entries}/{}/invoice", id(&bought));
    let found = scene.get(&place).await;
    let closing = found["current"]["closing_on"].clone();
    let route = "PUT /books/{book_id}/entries/{id}/invoice";
    let next = json!({ "closing_on": found["next"]["closing_on"] });
    scene.only_the_owner(route, &place, next).await;
    scene
        .only_the_owner(route, &place, json!({ "closing_on": closing }))
        .await;
    let uri = format!("{of_company}/cards/{}", id(&card));
    let pay = format!("{uri}/invoices/{}/payments", closing.as_str().unwrap());
    let payment = json!({ "action_id": new_id(), "total": 10_000, "account": account, "date": today.to_string() });
    let route = "POST /books/{book_id}/cards/{id}/invoices/{closing_on}/payments";
    let paid = scene.only_the_owner(route, &pay, payment).await;
    let undo = format!("{uri}/invoice-payments/{}", id(&paid));
    let route = "DELETE /books/{book_id}/cards/{id}/invoice-payments/{payment_id}";
    scene.only_the_owner(route, &undo, json!({})).await;

    let day = (today - Days::DAY).day();
    let charge = json!({
        "action_id": new_id(), "name": "Aluguel", "payment_method": "boleto", "card": null,
        "amount": 15_000, "frequency": "monthly", "month": null, "due_day": day,
        "notice_day": day, "category": category(0, "expense"), "subcategory": null,
        "responsible": member, "notify": true, "paid_until": (today - Days::days(2)).to_string(),
    });
    let charges = format!("{of_company}/charges");
    let made = scene
        .only_the_owner("POST /books/{book_id}/charges", &charges, charge.clone())
        .await;
    let uri = format!("{charges}/{}", id(&made));
    let payment = json!({ "due_date": yesterday, "date": yesterday, "amount": 15_000 });
    let route = "POST /books/{book_id}/charges/{id}/payments";
    scene
        .only_the_owner(route, &format!("{uri}/payments"), payment)
        .await;
    let payment: Uuid = sqlx::query_scalar("SELECT id FROM finance.charge_payments")
        .fetch_one(&pool)
        .await
        .unwrap();
    let route = "DELETE /books/{book_id}/charges/{id}/payments/{payment_id}";
    scene
        .only_the_owner(route, &format!("{uri}/payments/{payment}"), json!({}))
        .await;
    let version = scene.get(&uri).await["version"].clone();
    let change = with(&charge, json!({ "version": version, "amount": 100 }));
    let made = scene
        .only_the_owner("PUT /books/{book_id}/charges/{id}", &uri, change)
        .await;
    let body = json!({ "version": made["version"], "is_active": false });
    let route = "PUT /books/{book_id}/charges/{id}/activation";
    let made = scene
        .only_the_owner(route, &format!("{uri}/activation"), body)
        .await;
    let body = json!({ "version": made["version"] });
    let route = "POST /books/{book_id}/charges/{id}/end";
    scene
        .only_the_owner(route, &format!("{uri}/end"), body)
        .await;

    for (list, body, change) in [
        (
            "card-debts",
            json!({ "name": "Cartão antigo", "balance": 320_000, "monthly_rate": "12.50", "monthly_payment": 60_000, "card": null }),
            json!({ "name": "Outro cartão" }),
        ),
        (
            "loans",
            json!({ "name": "Carro", "installment": 125_000, "total_installments": 48, "paid_installments": 30, "next_due_on": "2026-01-31", "monthly_rate": "1.5" }),
            json!({ "name": "Outro carro" }),
        ),
        (
            "assets",
            json!({ "name": "Sala", "kind": "property", "value": 42_000_000, "valued_on": "2026-01-10", "note": null }),
            json!({ "name": "Outra sala" }),
        ),
    ] {
        let uri = format!("{of_company}/{list}");
        let route = format!("/books/{{book_id}}/{list}");
        let new = with(&body, json!({ "action_id": new_id() }));
        let made = scene
            .only_the_owner(&format!("POST {route}"), &uri, new)
            .await;
        let uri = format!("{uri}/{}", id(&made));
        let change = with(&with(&body, change), json!({ "version": made["version"] }));
        let made = scene
            .only_the_owner(&format!("PUT {route}/{{id}}"), &uri, change)
            .await;
        let uri = format!("{uri}?version={}", made["version"]);
        scene
            .only_the_owner(&format!("DELETE {route}/{{id}}"), &uri, json!({}))
            .await;
    }
    let loan = json!({
        "action_id": new_id(), "name": "Casa", "installment": 125_000, "total_installments": 48,
        "paid_installments": 30, "next_due_on": "2026-01-31", "monthly_rate": "1.5",
    });
    let uri = format!("{of_company}/loans");
    let loan = scene
        .only_the_owner("POST /books/{book_id}/loans", &uri, loan)
        .await;
    let uri = format!("{uri}/{}/payments", id(&loan));
    let payment = json!({ "number": 31, "amount": 125_000, "date": "2026-01-15", "category": category(0, "expense") });
    scene
        .only_the_owner("POST /books/{book_id}/loans/{id}/payments", &uri, payment)
        .await;
    let payment: Uuid = sqlx::query_scalar("SELECT id FROM finance.loan_payments")
        .fetch_one(&pool)
        .await
        .unwrap();
    let route = "DELETE /books/{book_id}/loans/{id}/payments/{payment_id}";
    scene
        .only_the_owner(route, &format!("{uri}/{payment}"), json!({}))
        .await;

    let uri = format!("{of_company}/budgets");
    let budget =
        json!({ "category": category(0, "expense"), "year": 2026, "month": 1, "amount": 50_000 });
    let made = scene
        .only_the_owner("POST /books/{book_id}/budgets", &uri, budget)
        .await;
    let uri = format!("{uri}/{}", id(&made));
    let change = json!({ "version": made["version"], "year": 2026, "month": 1, "amount": 60_000 });
    let made = scene
        .only_the_owner("PUT /books/{book_id}/budgets/{id}", &uri, change)
        .await;
    let uri = format!("{uri}?version={}&year=2026&month=1", made["version"]);
    scene
        .only_the_owner("DELETE /books/{book_id}/budgets/{id}", &uri, json!({}))
        .await;

    let uri = format!("{of_company}/opening-balances/2026");
    let route = "/books/{book_id}/opening-balances/{year}";
    let made = scene
        .only_the_owner(&format!("PUT {route}"), &uri, json!({ "amount": 1_000 }))
        .await;
    let uri = format!("{uri}?version={}", made["version"]);
    scene
        .only_the_owner(&format!("DELETE {route}"), &uri, json!({}))
        .await;

    let route = "/books/{book_id}/accounts/{id}/balances/{date}";
    let of_account = format!("{of_company}/accounts/{}", account.as_str().unwrap());
    let uri = format!("{of_account}/balances/{yesterday}");
    let body = json!({ "amount": 1_000, "version": null });
    let made = scene
        .only_the_owner(&format!("PUT {route}"), &uri, body)
        .await;
    let uri = format!("{uri}?version={}", made["version"]);
    scene
        .only_the_owner(&format!("DELETE {route}"), &uri, json!({}))
        .await;
    let savings = scene
        .only_the_owner(
            "POST /books/{book_id}/accounts",
            &format!("{of_company}/accounts"),
            json!({ "name": "Poupança" }),
        )
        .await;
    let moved = json!({
        "action_id": new_id(), "sender": account, "receiver": savings["id"],
        "date": yesterday, "amount": 1_000,
    });
    let uri = format!("{of_company}/account-moves");
    let made = scene
        .only_the_owner("POST /books/{book_id}/account-moves", &uri, moved)
        .await;
    let uri = format!("{uri}/{}", id(&made));
    scene
        .only_the_owner(
            "DELETE /books/{book_id}/account-moves/{id}",
            &uri,
            json!({}),
        )
        .await;

    for book in [&of_company, &of_personal] {
        let uri = format!("{book}/reserve");
        scene
            .only_the_owner("PUT /books/{book_id}/reserve", &uri, json!({ "months": 6 }))
            .await;
    }

    let ofx = "OFXHEADER:100\n<OFX><STMTTRN><DTPOSTED>20260110<TRNAMT>1500.00<FITID>A1<MEMO>Pix</STMTTRN></OFX>";
    let uri = format!(
        "/api/finance{of_company}/statement-imports?account={}",
        account.as_str().unwrap()
    );
    let upload = async |router: &Router, cookies: &str| {
        let request = Request::post(&uri)
            .header("content-type", "application/octet-stream")
            .header("sec-fetch-site", "same-origin")
            .header("cookie", cookies)
            .body(Body::from(ofx))
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let before = stored(&pool).await;
    assert_eq!(upload(&scene.chat, "").await.0, 403);
    assert_eq!(before, stored(&pool).await);
    let (status, sent) = upload(&scene.web, &scene.session).await;
    assert_eq!(status, 201, "{sent}");
    let route = "POST /api/finance/books/{book_id}/statement-imports";
    scene.tried.insert(route.into());
    let uri = format!(
        "{of_company}/statement-imports/{}/confirmation",
        id(&sent["data"]["import"])
    );
    let line = json!({ "number": 1, "situation": "new", "category": category(0, "income") });
    let route = "POST /books/{book_id}/statement-imports/{id}/confirmation";
    scene
        .only_the_owner(route, &uri, json!({ "lines": [line] }))
        .await;
    let uri = format!(
        "{of_company}/confirmed-imports/{}/undoing",
        id(&sent["data"]["import"])
    );
    let route = "POST /books/{book_id}/confirmed-imports/{id}/undoing";
    scene.only_the_owner(route, &uri, json!({})).await;

    let deals = [(); 2].map(|()| (new_id(), new_id()));
    let deliver = async |event_type: &str, (deal_id, closing_id): (Uuid, Uuid)| {
        let payload = json!({
            "deal_id": deal_id, "closing_id": closing_id, "closed_on": "2026-01-10",
            "sale_value_cents": 35_000_000, "fee_cents": 910_000, "fee_percentage": "2.6000",
            "parties": [{ "contact_id": new_id(), "role": "buyer" }],
        });
        let mut tx = pool.begin().await.unwrap();
        let event = OutboxEvent::new(workspace_id, event_type, payload);
        outbox::publish(&mut tx, &event).await.unwrap();
        tx.commit().await.unwrap();
        dispatch_all(&pool).await;
        let commission: Uuid =
            sqlx::query_scalar("SELECT id FROM finance.commissions WHERE closing_id = $1")
                .bind(closing_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        format!("/commissions/{commission}")
    };
    let reviewed = deliver(DEAL_CLOSED, deals[0]).await;
    for step in ["discard", "restore"] {
        let route = format!("POST /commissions/{{id}}/{step}");
        scene
            .only_the_owner(&route, &format!("{reviewed}/{step}"), json!({}))
            .await;
    }
    let commission = deliver(DEAL_CLOSED, deals[1]).await;
    let confirm = json!({
        "book": company, "category": category(0, "income"), "amount": 910_000,
        "date": "2026-01-10", "installments": 2,
    });
    let route = "POST /commissions/{id}/confirmation";
    scene
        .only_the_owner(route, &format!("{commission}/confirmation"), confirm)
        .await;
    let partner = json!({
        "version": 2, "name": "Corretora Inventada", "creci": "12345-F", "creci_state": "GO",
        "percentage": "40", "category": category(0, "expense"), "date": "2026-01-12",
    });
    let passed_on = json!({ "version": 3, "date": "2026-01-12" });
    for (method, path, version, body) in [
        ("PUT", "partner", "", partner),
        ("POST", "partner/settlement", "", passed_on),
        ("DELETE", "partner/settlement", "?version=4", json!({})),
        ("DELETE", "partner", "?version=5", json!({})),
    ] {
        let route = format!("{method} /commissions/{{id}}/{path}");
        scene
            .only_the_owner(&route, &format!("{commission}/{path}{version}"), body)
            .await;
    }
    let received: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.entries WHERE origin = 'commission' ORDER BY entry_date LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let route = "POST /books/{book_id}/entries/{id}/settlement";
    let settle = json!({ "version": 1, "date": "2026-01-10" });
    scene
        .only_the_owner(route, &format!("{entries}/{received}/settlement"), settle)
        .await;
    deliver(DEAL_REOPENED, deals[1]).await;
    let route = "POST /commissions/{id}/resolution";
    scene
        .only_the_owner(route, &format!("{commission}/resolution"), json!({}))
        .await;

    let (web, session) = (scene.web.clone(), scene.session.clone());
    let rental = rental_with_months(&web, &session, through_the_broker()).await;
    let receipt = json!({ "action_id": new_id(), "rental_version": 2, "month_version": 0,
        "record": { "kind": "receipt", "on": "2026-02-05", "amount_cents": 129_032 } });
    let uri = format!("{rental}/months/2026-01/records");
    let (status, saved) = call(&web, &session, "POST", &uri, receipt).await;
    assert_eq!(status, 200, "{saved}");
    dispatch_all(&pool).await;
    let waiting = scene.get("/rental-fees?view=to_review").await;
    let fee = format!("/rental-fees/{}", id(&waiting[0]));
    let route = "PUT /rental-fees/{id}/review";
    for answer in ["discarded", "to_review"] {
        let body = json!({ "answer": answer });
        scene
            .only_the_owner(route, &format!("{fee}/review"), body)
            .await;
    }
    let confirm = json!({ "book": company, "category": category(0, "income"), "amount": 12_903,
        "date": "2026-02-05" });
    // Another amount is a 409 for the owner: the chat is refused before what the review says.
    let stale = with(&confirm, json!({ "amount": 1 }));
    let uri = format!("/api/finance{fee}/confirmation");
    scene.refused("POST", &uri, &stale).await;
    let route = "POST /rental-fees/{id}/confirmation";
    scene
        .only_the_owner(route, &format!("{fee}/confirmation"), confirm)
        .await;

    let side = |book: &str, category: Value| json!({ "book": book, "category": category });
    for (place, other, of_other) in [(2, &branch, &of_branch), (1, &personal, &of_personal)] {
        let transfer = json!({
            "action_id": new_id(), "date": "2026-01-10", "amount": 5_000, "status": "settled",
            "description": "Retirada", "sender": side(&company, category(0, "withdrawal")),
            "receiver": side(other, category(place, "income")),
        });
        let made = scene
            .only_the_owner("POST /transfers", "/transfers", transfer)
            .await;
        let uri = format!("/transfers/{}", id(&made));
        let kept = |side: &Value| {
            let entry = &side["entry"];
            json!({
                "description": entry["description"], "category": entry["category"]["id"],
                "subcategory": null, "account": null, "note": null,
            })
        };
        let same = json!({
            "version": made["version"], "date": "2026-01-10", "amount": 5_000, "status": "settled",
            "sender": kept(&made["sender"]), "receiver": kept(&made["receiver"]), "expense": null,
        });
        let made = scene
            .only_the_owner("PUT /transfers/{id}", &uri, same.clone())
            .await;
        let change = with(
            &same,
            json!({ "version": made["version"], "amount": 6_000 }),
        );
        let made = scene
            .only_the_owner("PUT /transfers/{id}", &uri, change)
            .await;
        let uri = format!("{uri}?version={}", made["version"].as_str().unwrap());
        scene
            .only_the_owner("DELETE /transfers/{id}", &uri, json!({}))
            .await;

        let mut alone = Vec::new();
        for (book, uri, group) in [
            (0, &of_company, "withdrawal"),
            (place, of_other, "income"),
            (0, &of_company, "withdrawal"),
        ] {
            let body = json!({ "action_id": new_id(), "category": category(book, group), "account": null });
            let uri = format!("{uri}/entries");
            let made = scene
                .only_the_owner(register, &uri, with(&entry, body))
                .await;
            let book = if book == 0 { &company } else { other };
            alone.push(json!({ "book": book, "id": made[0]["id"], "version": made[0]["version"] }));
        }
        let pair = json!({ "entry": alone[0], "counterpart": alone[1] });
        let made = scene.only_the_owner("POST /pairs", "/pairs", pair).await;
        let uri = format!(
            "/transfers/{}/pair?version={}",
            id(&made),
            made["version"].as_str().unwrap()
        );
        scene
            .only_the_owner("DELETE /transfers/{id}/pair", &uri, json!({}))
            .await;
        let missing = json!({
            "action_id": new_id(), "description": "Outro lado", "entry": alone[2],
            "side": side(other, category(place, "income")),
        });
        scene
            .only_the_owner("POST /missing-sides", "/missing-sides", missing)
            .await;
    }
    let expense = json!({
        "action_id": new_id(), "book": company, "date": "2026-01-10", "amount": 700,
        "status": "settled", "description": "Papelaria",
        "expense": { "category": category(0, "expense") },
        "receiver": { "category": category(0, "contribution") },
    });
    let uri = "/personal-money-expenses";
    let route = format!("POST {uri}");
    let paid = side(&personal, category(1, "expense"));
    let paid = json!({ "action_id": new_id(), "sender": paid });
    let paid = with(&expense, paid);
    for expense in [expense, paid] {
        scene.only_the_owner(&route, uri, expense).await;
    }

    let writes: BTreeSet<String> = operations()
        .into_iter()
        .filter(|(method, path)| method != "GET" && path.starts_with("/api/finance"))
        .map(|(method, path)| format!("{method} {path}"))
        .collect();
    assert_eq!(scene.tried, writes);
}

#[sqlx::test(migrations = false)]
async fn the_chat_follows_the_session_the_account_and_the_role(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let session = ana.sign_in(&web).await;
    let (auth, _) = contexts(&pool);
    let user = session_of(&pool, ana.user_id).await;
    let actor = async |workspace_id| auth.assistant_actor(&user, workspace_id).await;

    let owner = actor(ana.workspace_id).await.unwrap();
    assert_eq!(owner.channel(), Channel::Assistant);
    assert_eq!(owner.workspace_id(), ana.workspace_id);
    assert!(owner.require("finance:access").is_ok());
    assert!(owner.require("customer:write").is_err());
    for other in [bia.workspace_id, Uuid::now_v7()] {
        let refused = actor(other).await.unwrap_err();
        assert!(matches!(refused, UseCaseError::WorkspaceChanged));
    }

    join_too(&pool, &ana, bia.workspace_id).await;
    let switch = json!({ "workspace_id": bia.workspace_id });
    let switched = call(&web, &session, "PUT", "/api/active-workspace", switch).await;
    assert!((200..300).contains(&switched.0), "{switched:?}");
    let refused = actor(ana.workspace_id).await.unwrap_err();
    assert!(matches!(refused, UseCaseError::WorkspaceChanged));
    assert!(actor(bia.workspace_id).await.is_ok());

    for (sql, is_open) in [
        (
            "UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1",
            false,
        ),
        (
            "UPDATE auth.workspaces SET suspended_at = NULL WHERE id = $1",
            true,
        ),
    ] {
        let changed = sqlx::query(sql).bind(bia.workspace_id);
        changed.execute(&pool).await.unwrap();
        let answer = actor(bia.workspace_id).await;
        assert_eq!(answer.is_ok(), is_open);
        if let Err(refused) = answer {
            assert!(matches!(refused, UseCaseError::AccountSuspended));
        }
        let another = actor(ana.workspace_id).await.unwrap_err();
        assert!(matches!(another, UseCaseError::WorkspaceChanged));
    }

    sqlx::query(
        "UPDATE auth.members SET role = 'finance' WHERE user_id = $1 AND workspace_id = $2",
    )
    .bind(ana.user_id)
    .bind(bia.workspace_id)
    .execute(&pool)
    .await
    .unwrap();
    let changed = actor(bia.workspace_id).await.unwrap();
    assert!(changed.require("customer:read").is_err());

    let ended = call(&web, &session, "POST", "/api/sign-out", json!({})).await;
    assert!((200..300).contains(&ended.0), "{ended:?}");
    let refused = actor(bia.workspace_id).await.unwrap_err();
    assert!(matches!(refused, UseCaseError::Unauthorized));
}

#[sqlx::test(migrations = false)]
async fn a_cookie_never_turns_the_chat_into_the_web(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (auth, _) = contexts(&pool);
    let user = session_of(&pool, scene.ana.user_id).await;
    let actor = auth.assistant_actor(&user, scene.ana.workspace_id).await;
    let chat = scene.web.clone().layer(Extension(actor.unwrap()));
    for (router, expected) in [(&scene.web, 200), (&chat, 403)] {
        let (status, _) = get_as(router, &scene.session, "/api/contacts").await;
        assert_eq!(status, expected);
    }
}

#[sqlx::test(migrations = false)]
async fn in_an_agency_the_chat_of_a_broker_sees_only_their_customers(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let (workspace_id, [ana, bia, caio]) = customer_ownership::agency(&pool).await;
    let (auth, _) = contexts(&pool);
    let mut brought = Vec::new();
    for person in [&bia, &caio] {
        let session = person.sign_in(&web).await;
        let name = "Cliente Inventado";
        brought.push(customer_ownership::register(&web, &session, name, Some("me")).await);
    }
    ana.sign_in(&web).await;
    for (person, mut expected) in [
        (&bia, vec![brought[0]]),
        (&caio, vec![brought[1]]),
        (&ana, brought.clone()),
    ] {
        let user = session_of(&pool, person.user_id).await;
        let actor = auth.assistant_actor(&user, workspace_id).await.unwrap();
        let chat = without_the_route_lock(&pool, actor);
        let (status, listed) = get_as(&chat, "", "/api/contacts").await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let listed = listed["data"].as_array().unwrap().iter();
        let mut found: Vec<Uuid> = listed.map(|row| id(row).parse().unwrap()).collect();
        found.sort();
        expected.sort();
        assert_eq!(found, expected);
        for contact in &brought {
            let (status, _) = get_as(&chat, "", &format!("/api/contacts/{contact}")).await;
            assert_eq!(status == StatusCode::OK, expected.contains(contact));
        }
    }
}
