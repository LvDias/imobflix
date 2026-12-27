use jsonwebtoken::{EncodingKey, Header, encode};

use super::assistant_locks::{contexts, operations, session_of, stored, with_ids};
use super::*;
use crate::terms_routes;

const ACCEPTANCES: &str = "/api/me/terms-acceptances";
const NOTICES: &str = "/api/me/terms-notices";
pub(super) const IN_FORCE: &str = "1.0@2026-01-01";
pub(super) const ANNOUNCED: &str = "1.0@2999-01-01";
pub(super) const WEBHOOK_KEY: &str = "0123456789abcdef0123456789abcdef";

pub(super) fn auth_asking_for(pool: &PgPool, versions: &str) -> AuthContext {
    auth_sending(pool, versions, Arc::new(InMemoryEmailGateway::default()))
}

pub(super) fn auth_sending(
    pool: &PgPool,
    versions: &str,
    emails: Arc<InMemoryEmailGateway>,
) -> AuthContext {
    AuthContext::new(
        pool.clone(),
        AuthConfig {
            terms: TermsSchedule::parse(versions).unwrap(),
            evolution_webhook_key: Some(WEBHOOK_KEY.into()),
            ..auth_config()
        },
        emails,
        Arc::new(InMemoryWhatsAppGateway::default()),
        Arc::new(InMemoryStorage::default()),
    )
}

pub(super) fn router_asking_for(pool: &PgPool, versions: &str) -> Router {
    let (_, customers) = contexts(pool);
    let auth = auth_asking_for(pool, versions);
    showing_the_active_account(http::router(
        pool.clone(),
        auth,
        customers,
        sites::configured(pool, []),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ))
}

fn answer(version: &str, accepted: bool) -> Value {
    json!({ "version": version, "accepted": accepted })
}

/// Written here again on purpose: a route that opens changes this list too.
const OPEN_ROUTES: &str = "\
    DELETE /api/assistant/conversations/{id}\n\
    DELETE /api/sessions\n\
    DELETE /api/sessions/{id}\n\
    GET /api/assistant/conversations\n\
    GET /api/assistant/conversations/{id}\n\
    GET /api/marketing-consent\n\
    GET /api/me\n\
    GET /api/me/data-copy\n\
    GET /api/me/requests-to-answer\n\
    GET /api/me/security-events\n\
    GET /api/me/terms-acceptances\n\
    GET /api/sessions\n\
    GET /api/terms\n\
    GET /api/two-factor\n\
    POST /api/contact-changes/{channel}/codes\n\
    POST /api/contact-changes/{channel}/confirm\n\
    POST /api/departures/{id}/requests/{request_id}/answer\n\
    POST /api/erasure-requests/{id}/contest\n\
    POST /api/me/data-copy\n\
    POST /api/me/terms-acceptances\n\
    POST /api/sessions/refresh\n\
    POST /api/sign-out\n\
    POST /api/two-factor\n\
    POST /api/two-factor/confirm\n\
    POST /api/two-factor/disable\n\
    PUT /api/active-workspace\n\
    PUT /api/contact-changes/email\n\
    PUT /api/contact-changes/phone\n\
    PUT /api/marketing-consent\n\
    PUT /api/password";

/// The same, for what opens only with departures on.
const ROUTES_TO_LEAVE: &str = "\
    GET /api/departure-preview\n\
    GET /api/departure-preview/customers\n\
    GET /api/departure-preview/customers/{id}\n\
    POST /api/member-departures/start";

#[test]
fn the_routes_open_before_accepting_are_only_these() {
    let always = [terms_routes::OPEN, terms_routes::OPEN_TO_ANSWER].concat();
    for (open, expected) in [
        (always, OPEN_ROUTES),
        (terms_routes::OPEN_TO_LEAVE.to_vec(), ROUTES_TO_LEAVE),
    ] {
        let open = open.iter().map(|(method, path)| format!("{method} {path}"));
        let mut open: Vec<_> = open.collect();
        open.sort();
        assert_eq!(open.join("\n"), expected);
    }
}

fn open_routes() -> Vec<(&'static str, &'static str)> {
    [
        terms_routes::OPEN,
        terms_routes::OPEN_TO_ANSWER,
        terms_routes::WITHOUT_SIGNING_IN,
    ]
    .concat()
}

/// Every other route is refused and changes nothing. Departures are off, so the ones to leave are closed too.
pub(super) async fn assert_the_rest_is_closed(pool: &PgPool, router: &Router, session: &str) {
    assert_closed_but(pool, router, session, &open_routes()).await;
}

/// The same with departures on: only the routes to leave are open besides.
pub(super) async fn assert_the_rest_is_closed_to_who_may_leave(
    pool: &PgPool,
    router: &Router,
    session: &str,
) {
    let open = [open_routes(), terms_routes::OPEN_TO_LEAVE.to_vec()].concat();
    assert_closed_but(pool, router, session, &open).await;
}

async fn assert_closed_but(
    pool: &PgPool,
    router: &Router,
    session: &str,
    open: &[(&'static str, &'static str)],
) {
    let mut routes = operations();
    routes.push(("POST".into(), "/api/webhooks/evolution".into()));
    get_as(router, session, "/api/me").await;
    let before = stored(pool).await;
    let mut closed = 0;
    for (method, path) in &routes {
        if open.contains(&(method.as_str(), path.as_str())) {
            continue;
        }
        let (status, body) = call(router, session, method, &with_ids(path), json!({})).await;
        let code = &body["error"]["code"];
        assert_eq!(
            (status, code),
            (403, &json!("terms_outdated")),
            "{method} {path}"
        );
        closed += 1;
    }
    assert!(closed > 150, "{closed}");
    assert_eq!(before, stored(pool).await);
}

#[sqlx::test(migrations = false)]
async fn every_route_is_closed_to_whoever_did_not_accept_except_an_exact_list(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router_asking_for(&pool, IN_FORCE);
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let mut routes = operations();
    routes.push(("GET".into(), "/api/openapi.json".into()));
    let open = open_routes();
    for (method, path) in &open {
        let exists = routes.iter().any(|(m, p)| m == method && p == path);
        assert!(exists, "{method} {path}");
    }

    assert_the_rest_is_closed(&pool, &router, &session).await;

    for (method, path) in open {
        sqlx::query("UPDATE auth.sessions SET ended_at = NULL")
            .execute(&pool)
            .await
            .unwrap();
        let (_, body) = call(&router, &session, method, &with_ids(path), json!({})).await;
        assert_ne!(body["error"]["code"], "terms_outdated", "{method} {path}");
    }
    let (status, body) = call(&router, "", "GET", "/api/contacts", json!({})).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (401, &json!("unauthorized"))
    );
}

#[sqlx::test(migrations = false)]
async fn the_whatsapp_webhook_is_answered_without_a_session_while_terms_are_pending(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router_asking_for(&pool, IN_FORCE);
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert_eq!(me["data"]["pending_terms"]["outdated"], true);
    let expires_at = clock::now().unix_timestamp() + 600;
    let claims = json!({ "exp": expires_at, "app": "evolution", "action": "webhook" });
    let key = EncodingKey::from_secret(WEBHOOK_KEY.as_bytes()).unwrap();
    let token = encode(&Header::default(), &claims, &key).unwrap();
    let event = json!({ "event": "connection.update", "data": { "state": "open" } });

    for (authorization, status) in [(format!("Bearer {token}"), 204), (String::new(), 401)] {
        let request = Request::post("/api/webhooks/evolution")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, authorization)
            .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
            .body(Body::from(event.to_string()))
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status().as_u16(), status);
    }
}

#[sqlx::test(migrations = false)]
async fn each_person_accepts_the_version_shown_and_only_for_themselves(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router_asking_for(&app, IN_FORCE);
    let auth = auth_asking_for(&app, IN_FORCE);
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "assistant").await;
    let ana_session = ana.sign_in(&router).await;
    let bia_session = bia.sign_in(&router).await;
    let user = session_of(&pool, ana.user_id).await;
    let chat = async || auth.assistant_actor(&user, ana.workspace_id).await;

    let (_, me) = get_as(&router, &ana_session, "/api/me").await;
    assert_eq!(
        me["data"]["pending_terms"],
        json!({
            "version": "1.0",
            "effective_on": "2026-01-01",
            "outdated": true,
            "active_workspace_id": ana.workspace_id,
            "owns_an_account": true
        })
    );
    assert_eq!(me["data"]["workspace"], Value::Null);
    assert!(me["data"].get("workspaces").is_none());
    assert!(matches!(chat().await, Err(UseCaseError::TermsOutdated)));

    let consent = |granted: bool| json!({ "granted": granted, "version": "0.1" });
    let uri = "/api/marketing-consent";
    let granted = call(&router, &ana_session, "PUT", uri, consent(true)).await;
    assert_eq!(granted.0, 403);
    assert_eq!(granted.1["error"]["code"], "terms_outdated");
    let withdrawn = call(&router, &ana_session, "PUT", uri, consent(false)).await;
    assert_eq!(withdrawn.0, 200);

    for (body, status) in [
        (answer("0.1", true), 409),
        (answer("1.1", true), 409),
        (json!({}), 409),
        (answer("1.0", false), 422),
    ] {
        let refused = call(&router, &ana_session, "POST", ACCEPTANCES, body.clone()).await;
        assert_eq!(refused.0, status, "{body}");
    }
    let (_, none) = get_as(&router, &ana_session, ACCEPTANCES).await;
    assert_eq!(none["meta"]["total"], 0);

    let mut accepted = Vec::new();
    for _ in 0..2 {
        let body = answer("1.0", true);
        let (status, body) = call(&router, &ana_session, "POST", ACCEPTANCES, body).await;
        assert_eq!(status, 200);
        accepted.push(body["data"].clone());
    }
    assert_eq!(accepted[0], accepted[1]);
    let (_, listed) = get_as(&router, &ana_session, ACCEPTANCES).await;
    assert_eq!(listed["data"], json!([accepted[0]]));

    let (_, me) = get_as(&router, &ana_session, "/api/me").await;
    assert!(me["data"].get("pending_terms").is_none());
    assert_eq!(me["data"]["workspace"]["id"], json!(ana.workspace_id));
    assert_eq!(get_as(&router, &ana_session, "/api/contacts").await.0, 200);
    assert!(chat().await.is_ok());
    let (status, body) = get_as(&router, &bia_session, "/api/contacts").await;
    assert_eq!(status, 403);
    assert_eq!(body["error"]["code"], "terms_outdated");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn whoever_has_to_accept_learns_only_the_active_account_and_whether_they_own_one(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router_asking_for(&app, IN_FORCE);
    let (_, [owner, broker, other]) = customer_ownership::agency(&pool).await;
    let person = async |email: &'static str, phone: &str, document: &str| {
        Person::insert(&pool, email, phone, document, "owner").await
    };
    let dora = person("dora@example.com", "+5562900000008", "52998224725").await;
    let eva = person("eva@example.com", "+5562900000009", "11144477735").await;
    let end = async |person: &Person, workspace_id: Uuid| {
        sqlx::query(
            "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1 AND workspace_id = $2",
        )
        .bind(person.user_id)
        .bind(workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    };
    let assert_told = async |session: &str, id: Option<Uuid>, owns_an_account: bool| {
        let (status, me) = get_as(&router, session, "/api/me").await;
        assert_eq!(status, 200);
        assert_eq!(
            me["data"]["pending_terms"],
            json!({
                "version": "1.0",
                "effective_on": "2026-01-01",
                "outdated": true,
                "active_workspace_id": id,
                "owns_an_account": owns_an_account
            })
        );
        assert_eq!(me["data"]["workspace"], Value::Null);
        assert!(me["data"].get("workspaces").is_none());
    };
    let agency = owner.workspace_id;

    let session = owner.sign_in(&router).await;
    assert_told(&session, Some(agency), true).await;

    let session = broker.sign_in(&router).await;
    assert_told(&session, Some(agency), false).await;
    end(&broker, agency).await;
    assert_told(&session, None, false).await;

    end(&other, agency).await;
    let session = other.sign_in(&router).await;
    assert_told(&session, None, false).await;

    join_too(&pool, &dora, eva.workspace_id).await;
    let session = dora.sign_in(&router).await;
    assert_told(&session, None, true).await;
    end(&dora, dora.workspace_id).await;
    let session = dora.sign_in(&router).await;
    assert_told(&session, Some(eva.workspace_id), false).await;
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn an_announced_version_can_be_accepted_early_and_stops_nobody(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router_asking_for(&pool, ANNOUNCED);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;

    assert_eq!(get_as(&router, &session, "/api/contacts").await.0, 200);
    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert_eq!(
        me["data"]["pending_terms"],
        json!({
            "version": "1.0",
            "effective_on": "2999-01-01",
            "outdated": false,
            "active_workspace_id": null,
            "owns_an_account": false
        })
    );
    assert_eq!(me["data"]["workspace"]["id"], json!(ana.workspace_id));
    let (_, terms) = get_as(&router, "", "/api/terms").await;
    assert_eq!(terms, json!({ "data": { "version": "0.1" } }));

    let body = answer("1.0", true);
    assert_eq!(
        call(&router, &session, "POST", ACCEPTANCES, body).await.0,
        200
    );
    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert!(me["data"].get("pending_terms").is_none());
}

#[sqlx::test(migrations = false)]
async fn the_api_role_sends_the_email_of_an_announced_version_and_records_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let context = auth_sending(&app, ANNOUNCED, emails.clone());

    let job = tokio::spawn(auth::announce_terms(context));
    let mut told = Vec::new();
    for _ in 0..500 {
        told = sqlx::query_scalar::<_, Uuid>(
            "SELECT user_id FROM auth.terms_emails WHERE sent_at IS NOT NULL",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        if !told.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    job.abort();

    assert_eq!(told, [ana.user_id]);
    let sent = emails.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, ana.email);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_version_that_only_tells_stops_nobody_and_shows_until_dismissed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router_asking_for(&app, "1.0@2026-01-01:notice");
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "assistant").await;
    let ana_session = ana.sign_in(&router).await;
    let bia_session = bia.sign_in(&router).await;
    let shown = json!({ "version": "1.0", "effective_on": "2026-01-01" });

    let (_, me) = get_as(&router, &ana_session, "/api/me").await;
    assert_eq!(me["data"]["terms_notice"], shown);
    assert!(me["data"].get("pending_terms").is_none());
    assert_eq!(get_as(&router, &ana_session, "/api/contacts").await.0, 200);

    let dismiss = async |version: &str| {
        let body = json!({ "version": version });
        call(&router, &ana_session, "POST", NOTICES, body).await.0
    };
    assert_eq!(dismiss("0.1").await, 409);
    for _ in 0..2 {
        assert_eq!(dismiss("1.0").await, 204);
    }
    let (_, me) = get_as(&router, &ana_session, "/api/me").await;
    assert!(me["data"].get("terms_notice").is_none());
    let (_, accepted) = get_as(&router, &ana_session, ACCEPTANCES).await;
    assert_eq!(accepted["meta"]["total"], 0);
    let (_, me) = get_as(&router, &bia_session, "/api/me").await;
    assert_eq!(me["data"]["terms_notice"], shown);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn without_a_version_in_the_configuration_nobody_is_asked(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;

    assert_eq!(get_as(&router, &session, "/api/contacts").await.0, 200);
    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert!(me["data"].get("pending_terms").is_none());
    let (_, terms) = get_as(&router, "", "/api/terms").await;
    assert_eq!(terms, json!({ "data": { "version": "0.1" } }));
    for version in ["0.1", "1.0", ""] {
        let body = answer(version, true);
        assert_eq!(
            call(&router, &session, "POST", ACCEPTANCES, body).await.0,
            409
        );
    }
}
