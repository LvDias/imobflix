//! The sites with what is really behind them: the properties and the profile, in the role of the API.

use ::sites::{SiteAccounts, SiteSwitches};
use customers::{SiteLeadEmail, SiteLeadMailer};
use shared_kernel::{Storage, UseCaseError};

use super::plain_logs::logs_of;
use super::properties::body as property_body;
use super::property_owners::{contact, set_owners, takes_the_role};
use super::sites::{any_body, arrangement, visit};
use super::*;
use crate::property_members::properties_context;
use crate::site_lead_mailer::EmailSiteLeadMailer;
use crate::site_ports;

const SITE: &str = "/api/public/sites/ana-exemplo";
const NEVER: &str = "/api/public/sites/ninguem";
const TABLES: [&str; 2] = ["properties.site_listings", "properties.site_listing_photos"];

fn router_with(
    pool: &PgPool,
    storage: &Arc<InMemoryStorage>,
    has_properties: bool,
    account: Uuid,
) -> Router {
    let config = AuthConfig {
        properties_enabled: has_properties,
        ..auth_config()
    };
    router_of(pool, storage, config, SiteAccounts::Only([account].into()))
}

fn router_of(
    pool: &PgPool,
    storage: &Arc<InMemoryStorage>,
    config: AuthConfig,
    accounts: SiteAccounts,
) -> Router {
    let has_properties = config.properties_enabled;
    let auth = AuthContext::new(
        pool.clone(),
        config,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
        storage.clone(),
    );
    let mut customers = customers_context(pool, &auth);
    customers.storage = storage.clone();
    let switches = SiteSwitches {
        is_enabled: true,
        accounts,
        is_indexed: false,
    };
    let sites = site_ports::context(
        &auth,
        &properties_context(pool.clone(), &auth, &customers, roomy()),
        &customers,
        switches,
        pool.clone(),
        "http://localhost:3000",
    );
    assert_eq!(sites.is_some(), has_properties);
    showing_the_active_account(http::router(
        pool.clone(),
        auth,
        customers,
        http::Configured {
            sites,
            ..http::Configured::default()
        },
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ))
}

async fn complete_profile(pool: &PgPool, person: &Person) {
    let sql = "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, \
         photo_workspace_id, photo_key, identification_version, creci_number, creci_state, creci_type, creci_status, \
         zip_code, street, street_number, district, city, state, cities, created_at, updated_at) \
         VALUES ($1, 'Ana Inventada', 'Ana Exemplo', 'cpf', '39053344705', $2, 'photo', 1, '12345', 'GO', 'individual', \
         'active', '74000000', 'Rua Inventada', '10', 'Centro', 'Goiânia', 'GO', '{Goiânia}', now(), now())";
    let insert = sqlx::query(sql)
        .bind(person.user_id)
        .bind(person.workspace_id);
    insert.execute(pool).await.unwrap();
}

/// For sale, with a ready photo and a signed authorization, and chosen for the site by its broker.
async fn publish(
    pool: &PgPool,
    (router, storage): (&Router, &InMemoryStorage),
    session: &str,
    ana: &Person,
) -> Uuid {
    let (status, answer) = call(router, session, "POST", "/api/properties", property_body()).await;
    assert_eq!(status, 201, "{answer}");
    let id: Uuid = answer["data"]["id"].as_str().unwrap().parse().unwrap();
    let photo = Uuid::now_v7();
    for sql in [
        "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, batch_id, \
         batch_place, position, status, content_type, sha256, size_bytes, versions_bytes, version_widths, \
         version_heights, attempts, next_attempt_at, created_at, updated_at) \
         VALUES ($3, $1, $2, $3, $3, $3, $3, 1, 1, 'ready', 'image/jpeg', sha256('x'), 10, 10, '{320}', '{240}', 1, \
         now(), now(), now())",
        "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, \
         starts_on, file_name, storage_key, content_type, size_bytes, sent_at, registered_by_member_id, created_at) \
         VALUES ($3, $1, $2, $3, 'sale', 'Ana', false, '2026-01-01', 'a.pdf', $3::text, 'application/pdf', 10, now(), $3, now())",
    ] {
        let insert = sqlx::query(sql).bind(ana.workspace_id).bind(id).bind(photo);
        insert.execute(pool).await.unwrap();
    }
    let key = format!("property-photos/{photo}/320.webp");
    let put = storage.put(ana.workspace_id, &key, vec![7], "image/webp");
    put.await.unwrap();
    let uri = format!("/api/site/listings/{id}");
    let (_, draft) = get_as(router, session, &uri).await;
    let listing = json!({ "version": 0, "source_hash": draft["data"]["source_hash"], "title": "Apartamento claro",
        "description": null, "photos": [{ "photo_id": photo, "caption": null }], "is_checked": true,
        "accepts_findings": false });
    let (status, saved) = call(router, session, "PUT", &uri, listing).await;
    assert_eq!(status, 200, "{saved}");
    id
}

async fn turn(router: &Router, session: &str, is_on: bool) {
    let (_, site) = get_as(router, session, "/api/site").await;
    let body = json!({ "is_on": is_on, "version": site["data"]["version"] });
    let (status, saved) = call(router, session, "PUT", "/api/site/state", body).await;
    assert_eq!(status, 200, "{saved}");
}

async fn open_site(router: &Router, session: &str) {
    let address = json!({ "address": "ana-exemplo", "version": 0 });
    let form = json!({ "version": 0, "is_active": true, "policy_url": null,
        "consent_text": "Autorizo Ana Exemplo a me responder sobre imóveis." });
    for (uri, body) in [("/api/site/address", address), ("/api/site/form", form)] {
        let (status, saved) = call(router, session, "PUT", uri, body).await;
        assert_eq!(status, 200, "{saved}");
    }
    turn(router, session, true).await;
}

async fn status_of(router: &Router, uri: &str) -> u16 {
    let mut request = Request::get(uri).body(Body::empty()).unwrap();
    let peer = ConnectInfo(SocketAddr::from(([192, 0, 2, 9], 4000)));
    request.extensions_mut().insert(peer);
    let response = router.clone().oneshot(request).await.unwrap();
    response.status().as_u16()
}

#[sqlx::test(migrations = false)]
async fn the_api_saves_a_property_while_the_sites_are_off(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    for table in TABLES {
        for privilege in ["SELECT", "INSERT", "UPDATE", "DELETE", "TRUNCATE"] {
            let may: bool = sqlx::query_scalar("SELECT has_table_privilege($1, $2)")
                .bind(table)
                .bind(privilege)
                .fetch_one(&app)
                .await
                .unwrap();
            assert_eq!(may, privilege != "TRUNCATE", "{privilege} {table}");
        }
    }
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let mut property = property_body();
    let (status, saved) = call(
        &router,
        &session,
        "POST",
        "/api/properties",
        property.clone(),
    )
    .await;
    assert_eq!(status, 201, "{saved}");
    let uri = format!("/api/properties/{}", saved["data"]["id"].as_str().unwrap());

    property["sale_price_cents"] = json!(200);
    property["district"] = json!("Setor Inventado");
    property["version"] = saved["data"]["version"].clone();
    let (status, saved) = call(&router, &session, "PATCH", &uri, property).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["data"]["sale_price_cents"], 200);
    let version = &saved["data"]["version"];
    let removed = format!("{uri}?version={version}");
    let (status, answer) = call(&router, &session, "DELETE", &removed, json!({})).await;
    assert!((200..300).contains(&status), "{status} {answer}");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn without_the_properties_there_is_no_site_and_with_them_again_it_is_as_it_was(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let on = router_with(&app, &storage, true, ana.workspace_id);
    let off = router_with(&app, &storage, false, ana.workspace_id);
    let session = ana.sign_in(&on).await;
    open_site(&on, &session).await;
    let kept = publish(&pool, (&on, &storage), &session, &ana).await;
    let expires = publish(&pool, (&on, &storage), &session, &ana).await;
    let list = format!("{SITE}/listings?purpose=sale");
    let shown = async || {
        let (status, page) = get_as(&on, "", &list).await;
        assert_eq!(status, 200, "{page}");
        let items = page["data"].as_array().unwrap().clone();
        (page["meta"]["total"].clone(), items)
    };
    let before = shown().await;
    assert_eq!(before.0, 2);

    // Off, at once: what never existed answers the same.
    let unknown = get_as(&off, "", "/api/nope").await;
    for uri in [SITE, NEVER, &list, "/api/site"] {
        let session = if uri == "/api/site" { &session } else { "" };
        assert_eq!(get_as(&off, session, uri).await, unknown, "{uri}");
    }
    let (_, me) = get_as(&off, &session, "/api/me").await;
    assert_eq!(me["data"].get("site_enabled"), None);

    assert_eq!(shown().await, before);
    let (_, me) = get_as(&on, &session, "/api/me").await;
    assert_eq!(me["data"]["site_enabled"], true);

    // The profile says what is missing, and the site refuses it.
    let photo: Uuid = sqlx::query_scalar("SELECT public_key FROM properties.site_listing_photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    let pages = [
        SITE.to_string(),
        list.clone(),
        format!("{SITE}/listings/IM-0001"),
        format!("/api/public/site-photos/{photo}/320"),
    ];
    for page in &pages {
        assert_eq!(status_of(&on, page).await, 200, "{page}");
    }
    let profile = "SELECT to_jsonb(p) FROM auth.broker_profiles p";
    let whole: Value = sqlx::query_scalar(profile).fetch_one(&pool).await.unwrap();
    for without in [
        "professional_name = NULL",
        "document_type = NULL, document = NULL",
        "photo_workspace_id = NULL, photo_key = NULL",
        "zip_code = NULL",
        "cities = '{}'",
        "creci_number = NULL, creci_state = NULL, creci_type = NULL, creci_status = NULL",
    ] {
        let sql = format!("UPDATE auth.broker_profiles SET {without}");
        let change = sqlx::query(sqlx::AssertSqlSafe(sql));
        change.execute(&pool).await.unwrap();
        for page in &pages {
            assert_eq!(status_of(&on, page).await, 404, "{without}: {page}");
        }
        let back = "UPDATE auth.broker_profiles p SET (professional_name, document_type, document, photo_workspace_id, \
             photo_key, zip_code, cities, creci_number, creci_state, creci_type, creci_status) = \
             (SELECT professional_name, document_type, document, photo_workspace_id, photo_key, zip_code, cities, \
             creci_number, creci_state, creci_type, creci_status \
             FROM jsonb_populate_record(NULL::auth.broker_profiles, $1))";
        sqlx::query(back).bind(&whole).execute(&pool).await.unwrap();
        assert_eq!(status_of(&on, SITE).await, 200, "{without}");
    }
    turn(&on, &session, false).await;
    for page in &pages {
        assert_eq!(status_of(&on, page).await, 404, "off: {page}");
    }
    turn(&on, &session, true).await;

    // What was over meanwhile does not come back.
    let over = "UPDATE properties.authorizations SET ends_on = '2026-01-02' WHERE property_id = $1";
    sqlx::query(over)
        .bind(expires)
        .execute(&pool)
        .await
        .unwrap();
    let after = shown().await;
    assert_eq!(after.0, 1);
    assert!(before.1.contains(&after.1[0]));
    let of_the_other = "UPDATE properties.properties SET status = 'off_market' WHERE id = $1";
    sqlx::query(of_the_other)
        .bind(kept)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(shown().await.0, 0);

    // One that is closed for any other reason answers as one that never existed.
    let nobody = get_as(&on, "", NEVER).await;
    assert_eq!(nobody.0, 404);
    let suspend = async |at: &str| {
        let sql = format!("UPDATE auth.workspaces SET suspended_at = {at}");
        let suspend = sqlx::query(sqlx::AssertSqlSafe(sql));
        suspend.execute(&pool).await.unwrap();
    };
    suspend("now()").await;
    assert_eq!(get_as(&on, "", SITE).await, nobody);
    suspend("NULL").await;
    assert_eq!(get_as(&on, "", SITE).await.0, 200);
    let creci = async |status: &str| {
        let change = sqlx::query("UPDATE auth.broker_profiles SET creci_status = $1").bind(status);
        change.execute(&pool).await.unwrap();
    };
    creci("suspended").await;
    assert_eq!(get_as(&on, "", SITE).await, nobody);
    creci("active").await;
    turn(&on, &session, false).await;
    assert_eq!(get_as(&off, "", SITE).await, unknown);
    assert_eq!(get_as(&on, "", SITE).await, nobody);
    let (_, site) = get_as(&on, &session, "/api/site").await;
    assert_eq!(site["data"]["turned_on_at"], Value::Null, "{site}");
    app.close().await;
}

/// The public look of the site, read again from the database.
async fn shown_look(router: &Router) -> Value {
    let (status, page) = get_as(router, "", SITE).await;
    assert_eq!(status, 200, "{page}");
    page["data"]["look"].clone()
}

#[sqlx::test(migrations = false)]
async fn a_template_is_chosen_seen_by_everyone_and_undone(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let router = router_with(&app, &storage, true, ana.workspace_id);
    let session = ana.sign_in(&router).await;
    open_site(&router, &session).await;
    publish(&pool, (&router, &storage), &session, &ana).await;
    let before = shown_look(&router).await;
    assert_eq!(before["opening"]["size"], "large");

    let (_, mine) = get_as(&router, &session, "/api/site").await;
    let body = json!({ "version": mine["data"]["version"], "ready": "direct" });
    let (status, chosen) = call(&router, &session, "PUT", "/api/site/look", body).await;
    assert_eq!(status, 200, "{chosen}");
    let direct = shown_look(&router).await;
    assert_eq!(direct["opening"]["size"], "small");
    let (_, mine) = get_as(&router, &session, "/api/site").await;
    assert_eq!(mine["data"], chosen["data"]);

    let undo = "/api/site/look/undo";
    let body = json!({ "version": chosen["data"]["version"] });
    let (status, undone) = call(&router, &session, "POST", undo, body).await;
    assert_eq!(status, 200, "{undone}");
    assert_eq!(shown_look(&router).await, before);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_look_that_cannot_be_read_is_told_to_the_account_and_not_logged_by_a_visit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let router = router_with(&app, &storage, true, ana.workspace_id);
    let session = ana.sign_in(&router).await;
    open_site(&router, &session).await;
    let later = json!({ "format": 2, "from": "inventado" });
    let before = json!({ "format": 2, "from": "inventado", "accent": "black" });
    let line = "a stored look of a site cannot be read";
    for (look, previous) in [(None, Some(&before)), (Some(&later), None)] {
        let write = "UPDATE sites.sites SET look = $1, previous_look = $2";
        let write = sqlx::query(write).bind(look).bind(previous);
        write.execute(&pool).await.unwrap();
        let (seen, logs) = logs_of(shown_look(&router)).await;
        assert_eq!(seen["opening"]["size"], "large");
        assert!(!logs.contains(line), "{logs}");
        let ((status, mine), logs) = logs_of(get_as(&router, &session, "/api/site")).await;
        assert_eq!(status, 200, "{mine}");
        assert_eq!(logs.matches(line).count(), 1, "{logs}");
        assert!(!logs.contains("inventado"), "{logs}");
        assert_eq!(mine["data"]["is_look_unreadable"], look.is_some());
    }
    let (_, mine) = get_as(&router, &session, "/api/site").await;
    let body = json!({ "version": mine["data"]["version"], "ready": "direct" });
    let (status, chosen) = call(&router, &session, "PUT", "/api/site/look", body).await;
    assert_eq!(status, 200, "{chosen}");
    assert_eq!(chosen["data"]["is_look_unreadable"], false);
    let (_, mine) = get_as(&router, &session, "/api/site").await;
    assert_eq!(mine["data"], chosen["data"]);
    app.close().await;
}

/// `site_enabled` is about the account, and each route refuses by itself who does not manage it.
#[sqlx::test(migrations = false)]
async fn who_does_not_manage_the_account_reaches_nothing_of_its_site(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let router = router_with(&app, &storage, true, ana.workspace_id);
    let paths = ::sites::ApiDoc::openapi();
    let paths = serde_json::to_value(paths).unwrap()["paths"].clone();
    for role in ["assistant", "broker", "finance"] {
        takes_the_role(&pool, &bia, &ana, role).await;
        let session = bia.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        assert_eq!(me["data"]["site_enabled"], true, "{role}");
        let permissions = me["data"]["workspace"]["permissions"].as_array().unwrap();
        assert!(!permissions.contains(&json!("workspace:write")), "{role}");
        let before = assistant_locks::stored(&pool).await;
        let mut asked = 0;
        for (path, operations) in paths.as_object().unwrap() {
            if path.starts_with("/public") {
                continue;
            }
            for method in operations.as_object().unwrap().keys() {
                let method = method.to_uppercase();
                let path = path.replace("{width}", "320");
                let mut uri = assistant_locks::with_ids(&format!("/api{path}"));
                uri += match (method.as_str(), path.as_str()) {
                    ("GET", "/site/address-availability") => "?address=bia-exemplo",
                    ("DELETE", _) => "?version=1",
                    _ => "",
                };
                let body = any_body(&uri);
                let (status, answer) = call(&router, &session, &method, &uri, body).await;
                assert_eq!(status, 403, "{role}: {method} {uri} {answer}");
                asked += 1;
            }
        }
        assert!(asked > 10, "{asked}");
        assert_eq!(assistant_locks::stored(&pool).await, before, "{role}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_photos_of_the_panel_and_of_the_public_are_the_ones_chosen(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let router = router_with(&app, &storage, true, ana.workspace_id);
    let session = ana.sign_in(&router).await;
    open_site(&router, &session).await;
    let id = publish(&pool, (&router, &storage), &session, &ana).await;
    let file: Uuid = sqlx::query_scalar("SELECT file_id FROM properties.photos")
        .fetch_one(&pool)
        .await
        .unwrap();

    let uri = format!("/api/site/listings/{id}");
    let (status, draft) = get_as(&router, &session, &uri).await;
    assert_eq!(status, 200, "{draft}");
    assert_eq!(draft["data"]["photos"][0]["is_chosen"], true);
    assert_eq!(draft["data"]["title"], "Apartamento claro");
    let (_, page) = get_as(&router, "", &format!("{SITE}/listings")).await;
    let card = &page["data"][0];
    assert!(!card.to_string().contains(&file.to_string()), "{card}");
    let photo: Uuid = sqlx::query_scalar("SELECT public_key FROM properties.site_listing_photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(card.to_string().contains(&photo.to_string()), "{card}");
    let request = Request::get(format!("/api/public/site-photos/{photo}/320"));
    let mut request = request.body(Body::empty()).unwrap();
    let peer = ConnectInfo(SocketAddr::from(([192, 0, 2, 9], 4000)));
    request.extensions_mut().insert(peer);
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 100).await.unwrap();
    assert_eq!(bytes.as_ref(), [7]);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_request_of_a_visitor_is_a_deal_of_the_broker_and_an_email_without_them(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let router = router_with(&app, &storage, true, ana.workspace_id);
    let session = ana.sign_in(&router).await;
    open_site(&router, &session).await;
    let property = publish(&pool, (&router, &storage), &session, &ana).await;
    let code = "UPDATE properties.site_listings SET code_number = 42";
    let same = "UPDATE properties.properties SET code_number = 42";
    for sql in [same, code] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }

    let leads = format!("{SITE}/leads");
    assert_eq!(visit(&router, [192, 0, 2, 1], "POST", &leads).await.0, 202);
    let linked: (Option<Uuid>, String) = sqlx::query_as(
        "SELECT d.property_id, l.property_of_interest FROM customers.leads l \
         JOIN customers.deals d ON d.id = l.deal_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(linked.0, Some(property), "{}", linked.1);
    assert!(linked.1.starts_with("IM-0042"), "{}", linked.1);

    let gateway = Arc::new(InMemoryEmailGateway::default());
    let mailer = |accounts: Option<Vec<Uuid>>| EmailSiteLeadMailer {
        pool: app.clone(),
        email_gateway: gateway.clone(),
        web_url: "https://app.example.com".into(),
        switches: accounts.map(|accounts| SiteSwitches {
            is_enabled: true,
            accounts: SiteAccounts::Only(accounts.into_iter().collect()),
            is_indexed: false,
        }),
    };
    let listed = || Some(vec![ana.workspace_id]);
    let email = SiteLeadEmail {
        workspace_id: ana.workspace_id,
        waiting_since: shared_kernel::clock::now(),
    };
    for nobody in [None, Some(vec![]), Some(vec![Uuid::nil()])] {
        let refused = mailer(nobody).send(&email).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound(_))));
    }
    for (closed, open) in [
        (
            "UPDATE sites.sites SET is_on = false, turned_on_at = NULL",
            "UPDATE sites.sites SET is_on = true, turned_on_at = now()",
        ),
        (
            "UPDATE auth.workspaces SET suspended_at = now()",
            "UPDATE auth.workspaces SET suspended_at = NULL",
        ),
        (
            "UPDATE auth.users SET deleted_at = now()",
            "UPDATE auth.users SET deleted_at = NULL",
        ),
    ] {
        sqlx::query(closed).execute(&pool).await.unwrap();
        let refused = mailer(listed()).send(&email).await;
        assert!(
            matches!(refused, Err(UseCaseError::NotFound(_))),
            "{closed}"
        );
        sqlx::query(open).execute(&pool).await.unwrap();
    }
    assert!(gateway.sent().is_empty());

    let emails = customers::site_lead_emails(app.clone(), Arc::new(mailer(listed())));
    for _ in 0..2 {
        emails.handle(shared_kernel::clock::now()).await.unwrap();
    }
    let sent = gateway.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, ana.email);
    let link = format!(
        "https://app.example.com/negocios?conta={}",
        ana.workspace_id
    );
    assert!(sent[0].text.contains(&link), "{}", sent[0].text);
    for told in ["Lia", "00000009", "IM-0042", "Apartamento"] {
        let text = format!("{} {}", sent[0].subject, sent[0].text);
        assert!(!text.contains(told), "{told}");
    }
    app.close().await;
}

/// As many queries for a site that is closed, whatever the reason, as for one that never existed.
#[sqlx::test(migrations = false)]
async fn a_closed_site_costs_what_costs_one_that_never_existed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let open = router_with(&app, &storage, true, ana.workspace_id);
    let session = ana.sign_in(&open).await;
    open_site(&open, &session).await;
    publish(&pool, (&open, &storage), &session, &ana).await;
    let photo: Uuid = sqlx::query_scalar("SELECT public_key FROM properties.site_listing_photos")
        .fetch_one(&pool)
        .await
        .unwrap();

    // Of one connection, which counts what it is asked.
    let one = PgPoolOptions::new().max_connections(1);
    let options = app.connect_options().as_ref().clone();
    let one = one.connect_with(options).await.unwrap();
    let visited = router_with(&one, &storage, true, ana.workspace_id);
    let other_list = router_with(&one, &storage, true, Uuid::now_v7());
    let count = async || -> i64 {
        let sql = "SELECT coalesce(sum(generic_plans + custom_plans), 0)::bigint FROM pg_prepared_statements \
             WHERE statement NOT LIKE '%pg_prepared_statements%'";
        sqlx::query_scalar(sql).fetch_one(&one).await.unwrap()
    };
    let cost = async |router: &Router, uri: &str| {
        let before = count().await;
        // As text: a photo has no JSON.
        let mut request = Request::get(uri).body(Body::empty()).unwrap();
        let peer = ConnectInfo(SocketAddr::from(([192, 0, 2, 9], 4000)));
        request.extensions_mut().insert(peer);
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 100_000).await.unwrap();
        (status, body, count().await - before)
    };
    let pages = [
        "",
        "/listings",
        "/listings/IM-0001",
        "/resolution?path=/",
        "/sitemap",
    ];
    let image = |key: Uuid| format!("/api/public/site-photos/{key}/320");
    let mut never = Vec::new();
    for page in pages {
        let answer = cost(&visited, &format!("{NEVER}{page}")).await;
        assert!(answer.2 > 0, "{page}");
        if page != "/sitemap" {
            let open = cost(&visited, &format!("{SITE}{page}")).await;
            assert_eq!(open.0, 200, "{page}");
            assert_ne!(open.1, answer.1, "{page}");
        }
        never.push(answer);
    }
    let no_image = cost(&visited, &image(Uuid::new_v4())).await;
    assert_eq!(no_image.0, 404);
    assert_eq!(status_of(&visited, &image(photo)).await, 200);

    let closed = async |router: &Router, why: &str| {
        for (page, never) in pages.iter().zip(&never) {
            let found = cost(router, &format!("{SITE}{page}")).await;
            assert_eq!(found, *never, "{why}: {page}");
        }
        assert_eq!(cost(router, &image(photo)).await, no_image, "{why}: photo");
    };
    closed(&other_list, "out of the list").await;
    for sql in [ASKED, APPROVED] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    for (close, open) in [
        (
            "UPDATE sites.sites SET is_on = false, turned_on_at = NULL",
            "UPDATE sites.sites SET is_on = true, turned_on_at = now()",
        ),
        (
            "UPDATE auth.workspaces SET suspended_at = now()",
            "UPDATE auth.workspaces SET suspended_at = NULL",
        ),
        (
            "UPDATE auth.broker_profiles SET creci_status = 'suspended'",
            "UPDATE auth.broker_profiles SET creci_status = 'active'",
        ),
        (SUSPENDED, APPROVED),
        (ANOTHER_NUMBER, SAME_NUMBER),
        (
            "UPDATE auth.broker_profiles SET cities = '{}'",
            "UPDATE auth.broker_profiles SET cities = '{Goiânia}'",
        ),
        (
            "UPDATE auth.users SET deleted_at = now()",
            "UPDATE auth.users SET deleted_at = NULL",
        ),
    ] {
        sqlx::query(close).execute(&pool).await.unwrap();
        closed(&visited, close).await;
        sqlx::query(open).execute(&pool).await.unwrap();
        assert_eq!(status_of(&visited, SITE).await, 200, "{open}");
    }
    one.close().await;
    app.close().await;
}

const ASKED: &str = "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, \
     creci_number, creci_state, creci_type, card_workspace_id, card_key, asked_at, version, created_at, updated_at) \
     SELECT user_id, full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, \
     photo_workspace_id, 'card', now(), 1, now(), now() FROM auth.broker_profiles";
/// Late to be repeated, and it counts all the same.
const APPROVED: &str = "UPDATE auth.creci_checks SET asked_at = NULL, card_workspace_id = NULL, card_key = NULL, \
     decision = 'approved', source = 'council_search', reason = NULL, decided_at = now(), \
     decided_by_user_id = gen_random_uuid(), check_again_on = '2020-01-01', barred_at = NULL";
const BAD_PHOTO: &str = "UPDATE auth.creci_checks SET asked_at = NULL, card_workspace_id = NULL, card_key = NULL, \
     decision = 'refused', source = NULL, reason = 'card_unreadable', check_again_on = NULL, decided_at = now(), \
     decided_by_user_id = gen_random_uuid()";
const NOT_FOUND: &str = "UPDATE auth.creci_checks SET decision = 'refused', source = NULL, reason = 'not_found', \
     check_again_on = NULL, barred_at = now()";
const SUSPENDED: &str = "UPDATE auth.creci_checks SET decision = 'suspended', source = NULL, reason = 'reported', \
     check_again_on = NULL, barred_at = now()";
/// As the server does it after an approval that no longer holds, or while barred.
const ASKED_AGAIN: &str = "UPDATE auth.creci_checks c SET asked_at = now(), card_workspace_id = p.photo_workspace_id, \
     card_key = 'card', creci_number = p.creci_number, barred_at = coalesce(c.barred_at, now()) \
     FROM auth.broker_profiles p WHERE p.user_id = c.user_id";
const ANOTHER_NUMBER: &str = "UPDATE auth.broker_profiles SET creci_number = '54321'";
const SAME_NUMBER: &str = "UPDATE auth.broker_profiles SET creci_number = '12345'";

/// The table of criterion 33 of `creci-review.md`: the list or `*`, with the review off and on.
#[sqlx::test(migrations = false)]
async fn a_site_is_on_the_air_while_the_check_of_the_creci_lets_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let router = |is_on: bool, accounts: SiteAccounts| {
        let config = AuthConfig {
            properties_enabled: true,
            creci_review: is_on.then_some(auth::CreciReviewAccounts::All),
            ..auth_config()
        };
        router_of(&app, &storage, config, accounts)
    };
    let only = |account: Uuid| SiteAccounts::Only([account].into());
    let by_hand = [false, true].map(|is_on| router(is_on, only(ana.workspace_id)));
    let every_checked = router(true, SiteAccounts::Checked);
    let of_others = [false, true].map(|is_on| router(is_on, only(Uuid::now_v7())));
    let without_review = &by_hand[0];
    let session = ana.sign_in(without_review).await;
    open_site(without_review, &session).await;
    let never = get_as(without_review, "", NEVER).await;
    assert_eq!(never.0, 404);

    let leads = format!("{SITE}/leads");
    // Who is in a list written by hand, and who is let in by `*`.
    for (change, in_the_list, checked) in [
        // Nobody ever asked: with the review off the site is as before the check existed.
        ("SELECT 1", true, false),
        (ASKED, true, false),
        (BAD_PHOTO, true, false),
        (NOT_FOUND, false, false),
        (ASKED_AGAIN, false, false),
        (BAD_PHOTO, false, false),
        (APPROVED, true, true),
        (ANOTHER_NUMBER, false, false),
        (SAME_NUMBER, true, true),
        (ANOTHER_NUMBER, false, false),
        (ASKED_AGAIN, false, false),
        (APPROVED, true, true),
        (SUSPENDED, false, false),
        (SAME_NUMBER, false, false),
        (ASKED_AGAIN, false, false),
        (BAD_PHOTO, false, false),
        (APPROVED, true, true),
    ] {
        sqlx::query(change).execute(&pool).await.unwrap();
        for (router, is_open) in [
            (&by_hand[0], in_the_list),
            (&by_hand[1], in_the_list),
            (&every_checked, checked),
            (&of_others[0], false),
            (&of_others[1], false),
        ] {
            let answer = get_as(router, "", SITE).await;
            if is_open {
                assert_eq!(answer.0, 200, "{change}");
            } else {
                assert_eq!(answer, never, "{change}");
                let lead = visit(router, [192, 0, 2, 3], "POST", &leads).await;
                assert_eq!(lead.0, 404, "{change}");
            }
        }
        // The panel opens all the same, and says what is missing without the reason of our team.
        for (router, is_open) in [(without_review, in_the_list), (&every_checked, checked)] {
            let (status, mine) = get_as(router, &session, "/api/site").await;
            assert_eq!(status, 200, "{change}");
            let expected = match is_open {
                true => json!(["on", []]),
                false => json!(["closed", ["creci_check"]]),
            };
            let shown = json!([mine["data"]["state"], mine["data"]["missing"]]);
            assert_eq!(shown, expected, "{change}");
        }
    }

    // A check that cannot be read closes the site: it is not the same as nobody being barred.
    sqlx::query("ALTER TABLE auth.creci_checks RENAME TO unread")
        .execute(&pool)
        .await
        .unwrap();
    for router in [&by_hand[0], &by_hand[1], &every_checked] {
        let failed = get_as(router, "", SITE).await;
        assert_eq!(failed.0, 500);
        assert_eq!(failed, get_as(router, "", NEVER).await);
    }
    app.close().await;
}

const MARK: &str = "PRIVADO7";

/// Writes the mark in every column of text that no page of the site should show, and answers which ones took it.
async fn marked(pool: &PgPool) -> Vec<String> {
    let columns: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT table_schema || '.' || table_name, column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema || '.' || table_name IN ('auth.broker_profiles', 'auth.workspaces', 'customers.contacts', \
           'properties.properties', 'properties.photos', 'properties.documents', 'properties.authorizations', \
           'sites.templates') \
         AND (data_type = 'text' OR data_type = 'ARRAY' AND udt_name = '_text') AND is_generated = 'NEVER' \
         AND (table_name <> 'broker_profiles' OR column_name NOT IN ('professional_name', 'creci_number', 'creci_state', \
           'cities', 'neighborhoods', 'specialties', 'languages', 'presentation'))",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut taken = Vec::new();
    for (table, column, kind) in columns {
        let value = if kind == "ARRAY" {
            format!("ARRAY['{MARK}']")
        } else {
            format!("'{MARK}'")
        };
        let sql = format!("UPDATE {table} SET {column} = {value}");
        match sqlx::query(sqlx::AssertSqlSafe(sql)).execute(pool).await {
            Ok(done) => {
                assert!(done.rows_affected() > 0, "{table} is empty");
                taken.push(format!("{table}.{column}"));
            }
            // A closed list of options, which has no text of anybody.
            Err(error) => {
                let code = error.as_database_error().and_then(|error| error.code());
                assert_eq!(code.as_deref(), Some("23514"), "{table}.{column}: {error}");
            }
        }
    }
    let links = json!([{ "network": "instagram", "address": MARK }]);
    sqlx::query("UPDATE auth.broker_profiles SET social_links = $1")
        .bind(links)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE auth.users SET name = $1")
        .bind(MARK)
        .execute(pool)
        .await
        .unwrap();
    taken
}

#[sqlx::test(migrations = false)]
async fn no_template_shows_anything_private_and_the_data_of_a_property_is_the_same_in_all(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    complete_profile(&pool, &ana).await;
    let storage = Arc::new(InMemoryStorage::default());
    let router = router_with(&app, &storage, true, ana.workspace_id);
    let session = ana.sign_in(&router).await;
    open_site(&router, &session).await;
    let id = publish(&pool, (&router, &storage), &session, &ana).await;
    let (_, saved) = get_as(&router, &session, &format!("/api/properties/{id}")).await;
    let version = saved["data"]["version"].as_i64().unwrap();
    let rui = json!({ "name": "Rui Inventado", "whatsapp": "62900000008", "source": "capture" });
    let rui = contact(&router, &session, rui).await;
    let set = set_owners(&router, &session, &id.to_string(), (version, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let document = "INSERT INTO properties.documents (id, workspace_id, property_id, kind, file_name, storage_key, \
         content_type, size_bytes, sent_by_member_id, created_at) \
         VALUES ($1, $2, $3, 'other', 'a.pdf', 'a', 'application/pdf', 10, $1, now())";
    let document = sqlx::query(document)
        .bind(Uuid::now_v7())
        .bind(ana.workspace_id);
    document.bind(id).execute(&pool).await.unwrap();

    let (key, photo, file): (Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT c.public_key, p.id, p.file_id FROM properties.site_listing_photos c \
         JOIN properties.photos p ON p.id = c.photo_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut look = arrangement();
    look["opening"]["picture"] = json!({ "source": "photo", "key": key });
    look["contact_page"]["picture"] = json!({ "source": "photo", "key": key });
    let template = json!({ "name": "Meu modelo", "accent": "blue", "look": look });
    let (status, own) = call(&router, &session, "POST", "/api/site/templates", template).await;
    assert_eq!(status, 201, "{own}");
    let own = own["data"]["id"].as_str().unwrap().to_string();

    let taken = marked(&pool).await;
    for column in [
        "auth.broker_profiles.full_name",
        "auth.broker_profiles.document",
        "auth.broker_profiles.street",
        "auth.broker_profiles.phones",
        "customers.contacts.name",
        "customers.contacts.notes",
        "properties.properties.street",
        "properties.properties.private_notes",
        "properties.documents.file_name",
        "properties.authorizations.given_to",
        "sites.templates.name",
    ] {
        assert!(taken.iter().any(|one| one == column), "{column} {taken:?}");
    }

    let user_id = ana.user_id;
    let hidden = [ana.workspace_id, user_id, id, photo, file].map(|id| id.to_string());
    let mut data_of_each = Vec::new();
    for chosen in [
        json!({ "ready": "showcase" }),
        json!({ "ready": "portrait" }),
        json!({ "ready": "direct" }),
        json!({ "ready": "districts" }),
        json!({ "template_id": own }),
    ] {
        let (_, site) = get_as(&router, &session, "/api/site").await;
        let mut body = chosen.clone();
        body["version"] = site["data"]["version"].clone();
        let (status, saved) = call(&router, &session, "PUT", "/api/site/look", body).await;
        assert_eq!(status, 200, "{saved}");
        let mut data = Vec::new();
        // Without /sitemap: this site is not for search engines, and it answers 404.
        for path in ["", "/listings", "/listings/IM-0001"] {
            let (status, page) = get_as(&router, "", &format!("{SITE}{path}")).await;
            assert_eq!(status, 200, "{chosen} {path} {page}");
            let text = page.to_string();
            assert!(!text.contains(MARK), "{chosen} {path} {text}");
            for id in hidden.iter().chain([&own, &rui]) {
                assert!(!text.contains(id), "{chosen} {path} {id} {text}");
            }
            if path.is_empty() {
                let picture = &page["data"]["look"]["opening"]["picture"];
                let has_photo = picture.to_string().contains(&key.to_string());
                assert_eq!(has_photo, chosen["template_id"] == json!(own), "{picture}");
                data.push(page["data"]["highlights"].clone());
            } else {
                data.push(page);
            }
        }
        data_of_each.push(data);
    }
    for data in &data_of_each {
        assert_eq!(*data, data_of_each[0]);
    }

    let seen = async |key: Uuid| {
        let mut look = look.clone();
        look["opening"]["picture"]["key"] = json!(key);
        let draft = json!({ "accent": "blue", "look": look });
        let (status, page) = call(&router, &session, "POST", "/api/site/preview", draft).await;
        assert_eq!(status, 200, "{page}");
        let text = page.to_string();
        assert!(!text.contains(MARK), "{text}");
        for id in hidden.iter().chain([&own, &rui]) {
            assert!(!text.contains(id), "{id} {text}");
        }
        page["data"]["look"]["opening"]["picture"].clone()
    };
    assert!(seen(key).await.to_string().contains(&key.to_string()));
    // The id of the photo in the panel is not the one of its public copy.
    assert_eq!(seen(photo).await, Value::Null);

    // With a text that waits for the broker, its photo is not public.
    sqlx::query("UPDATE properties.site_listings SET is_checked = false")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(seen(key).await, Value::Null);
    let (_, site) = get_as(&router, "", SITE).await;
    assert_eq!(site["data"]["look"]["opening"]["picture"], Value::Null);
    let template = json!({ "name": "Outro modelo", "accent": "blue", "look": look });
    let (status, refused) = call(&router, &session, "POST", "/api/site/templates", template).await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(refused["error"]["field"], "opening_picture");
    app.close().await;
}
