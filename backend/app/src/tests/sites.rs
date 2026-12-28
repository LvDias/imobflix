//! The routes of the sites as `http` serves them, with the real database of the sites and nothing behind the ports.

use ::sites::{
    Broker, BrokerCreci, BrokerDirectory, FormSettings, Highlights, KeyedPhoto, ListingAddress,
    ListingCard, ListingCounts, ListingDesk, ListingDraft, ListingFilter, ListingPage, ListingRow,
    ListingRowFilter, PortraitPreparer, PreparedImage, SaveFormSettings, SaveListing, ShownCounts,
    ShownForm, SiteAccounts, SiteForm, SiteLead, SiteListing, SiteListings, SitePorts,
    SiteSwitches, SitesContext,
};
use async_trait::async_trait;
use shared_kernel::{OpenedFile, PageRequest};
use sqlx::Row;

use super::account_closure::{ASKED, run as run_script, script};
use super::*;
use crate::erase_site;

const PHOTO: &str = "/api/public/site-photos/019b0000-0000-7000-8000-000000000001/320";

/// Every broker may have a site, no property is on one, and each question is counted.
#[derive(Default)]
pub(super) struct Ports {
    questions: Mutex<Vec<&'static str>>,
    account_of_the_photo: Mutex<Option<Uuid>>,
}

impl Ports {
    fn asked(&self, question: &'static str) {
        self.questions.lock().unwrap().push(question);
    }

    fn count(&self, question: &str) -> usize {
        let questions = self.questions.lock().unwrap();
        questions.iter().filter(|one| **one == question).count()
    }
}

#[async_trait]
impl BrokerDirectory for Ports {
    async fn find(&self, _: Uuid) -> Result<Option<Broker>, UseCaseError> {
        self.asked("broker");
        Ok(Some(Broker {
            user_id: Uuid::nil(),
            professional_name: Some("Ana Exemplo".into()),
            creci: Some(BrokerCreci {
                number: "00000".into(),
                state: "GO".into(),
                is_company: false,
            }),
            presentation: None,
            cities: Vec::new(),
            neighborhoods: Vec::new(),
            specialties: Vec::new(),
            languages: Vec::new(),
            photo_key: None,
            missing: Vec::new(),
        }))
    }

    async fn photo(&self, _: Uuid) -> Result<Option<Vec<u8>>, UseCaseError> {
        Ok(None)
    }
}

#[async_trait]
impl SiteListings for Ports {
    async fn counts(&self, _: Uuid) -> Result<ShownCounts, UseCaseError> {
        Ok(ShownCounts::default())
    }

    async fn page(
        &self,
        _: Uuid,
        _: &ListingFilter,
        _: PageRequest,
    ) -> Result<ListingPage, UseCaseError> {
        Err(UseCaseError::NotFound("listing"))
    }

    async fn find(&self, _: Uuid, _: i32) -> Result<Option<SiteListing>, UseCaseError> {
        self.asked("listing");
        Ok(None)
    }

    async fn similar(&self, _: Uuid, _: i32, _: u32) -> Result<Vec<ListingCard>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn highlights(&self, _: Uuid) -> Result<Highlights, UseCaseError> {
        Ok(Highlights {
            are_chosen: false,
            items: Vec::new(),
        })
    }

    async fn addresses(&self, _: Uuid) -> Result<Vec<ListingAddress>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn keyed_photos(&self, _: Uuid, _: &[Uuid]) -> Result<Vec<KeyedPhoto>, UseCaseError> {
        Ok(Vec::new())
    }

    async fn account_of_photo(&self, _: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        self.asked("photo");
        Ok(*self.account_of_the_photo.lock().unwrap())
    }

    async fn photo(&self, _: Uuid, _: u32) -> Result<Option<OpenedFile>, UseCaseError> {
        Ok(Some(b"photo".to_vec().into()))
    }
}

#[async_trait]
impl ListingDesk for Ports {
    async fn counts(&self, _: &Actor) -> Result<ListingCounts, UseCaseError> {
        Ok(ListingCounts::default())
    }

    async fn list(
        &self,
        _: &Actor,
        _: &ListingRowFilter,
        _: PageRequest,
    ) -> Result<(Vec<ListingRow>, u64), UseCaseError> {
        Ok((Vec::new(), 0))
    }

    async fn draft(&self, _: &Actor, _: Uuid) -> Result<ListingDraft, UseCaseError> {
        Err(UseCaseError::NotFound("property"))
    }

    async fn save(&self, _: &Actor, _: SaveListing) -> Result<ListingRow, UseCaseError> {
        Err(UseCaseError::NotFound("property"))
    }

    async fn take_off(&self, _: &Actor, _: Uuid, _: i64) -> Result<ListingRow, UseCaseError> {
        Err(UseCaseError::NotFound("property"))
    }

    async fn highlight(&self, _: &Actor, _: &[Uuid]) -> Result<(), UseCaseError> {
        Ok(())
    }
}

#[async_trait]
impl SiteForm for Ports {
    async fn shown(&self, _: Uuid) -> Result<Option<ShownForm>, UseCaseError> {
        Ok(Some(ShownForm {
            consent_text: "Autorizo o contato.".into(),
            consent_version: 1,
            notice: None,
            policy_url: None,
            policy_name: None,
        }))
    }

    async fn receive(&self, _: Uuid, _: SiteLead, _: ClientIp) -> Result<(), UseCaseError> {
        self.asked("lead");
        Ok(())
    }

    async fn settings(&self, _: &Actor) -> Result<FormSettings, UseCaseError> {
        Ok(FormSettings {
            version: 1,
            is_active: true,
            consent_text: Some("Autorizo o contato.".into()),
            consent_version: Some(1),
            notice: None,
            policy_url: None,
        })
    }

    async fn save(&self, actor: &Actor, _: SaveFormSettings) -> Result<FormSettings, UseCaseError> {
        self.settings(actor).await
    }
}

#[async_trait]
impl PortraitPreparer for Ports {
    async fn prepare(&self, _: Vec<u8>, _: &[u32]) -> Result<Vec<PreparedImage>, UseCaseError> {
        Ok(Vec::new())
    }
}

fn context(
    pool: &PgPool,
    ports: &Arc<Ports>,
    accounts: impl IntoIterator<Item = Uuid>,
) -> SitesContext {
    let site_ports = SitePorts {
        brokers: ports.clone(),
        listings: ports.clone(),
        forms: ports.clone(),
    };
    SitesContext {
        pool: pool.clone(),
        public_pool: pool.clone(),
        encryption: encryption(),
        storage: Arc::new(InMemoryStorage::default()),
        switches: SiteSwitches {
            is_enabled: true,
            accounts: SiteAccounts::Only(accounts.into_iter().collect()),
            is_indexed: false,
        },
        of_panel: site_ports.clone(),
        of_public: site_ports,
        desk: ports.clone(),
        portraits: ports.clone(),
    }
}

pub(super) fn arrangement() -> Value {
    json!({
        "opening": { "size": "small", "picture": null },
        "home": [{ "block": "search" }, { "block": "contact" }],
        "contact_page": { "picture": null },
    })
}

/// With what every route of the panel asks for: each one takes its part, and the ones of the look refuse the rest.
pub(super) fn any_body(path: &str) -> Value {
    match path {
        "/api/site/look" => json!({ "version": 1, "ready": "direct" }),
        "/api/site/look/undo" => json!({ "version": 1 }),
        "/api/site/preview" => json!({ "accent": "blue", "look": arrangement() }),
        "/api/site/templates" => {
            json!({ "name": "Meu modelo", "accent": "blue", "look": arrangement() })
        }
        path if path.starts_with("/api/site/templates/") => {
            json!({ "version": 1, "name": "Meu modelo", "accent": "blue", "look": arrangement() })
        }
        _ => json!({
            "version": 1, "address": "bia-exemplo", "is_on": true, "is_used": true, "headline": null, "accent": "blue",
            "source_hash": "x",
            "whatsapp": null, "property_ids": [], "title": null, "description": null, "photos": [], "is_checked": true,
            "is_active": true, "consent_text": "Autorizo o contato.", "notice": null, "policy_url": null,
        }),
    }
}

pub(super) fn encryption() -> Encryption {
    Encryption::from_hex(&"01".repeat(32)).unwrap()
}

/// With the chat, the sites and the catalogue on, so that every route of the contract exists.
pub(super) fn configured(
    pool: &PgPool,
    accounts: impl IntoIterator<Item = Uuid>,
) -> http::Configured {
    http::Configured {
        chat: assistant_on(),
        sites: Some(context(pool, &Arc::default(), accounts)),
        catalogue: Some(super::catalogue::context(pool)),
    }
}

fn router_of(pool: &PgPool, sites: Option<SitesContext>) -> Router {
    let (auth, customers) = assistant_locks::contexts(pool);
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

async fn open_site(router: &Router, person: &Person, address: &str) -> String {
    let session = person.sign_in(router).await;
    let body = json!({ "address": address, "version": 0 });
    let (status, saved) = call(router, &session, "PUT", "/api/site/address", body).await;
    assert_eq!(status, 200, "{saved}");
    let body = json!({ "is_on": true, "version": saved["data"]["version"] });
    let (status, saved) = call(router, &session, "PUT", "/api/site/state", body).await;
    assert_eq!(status, 200, "{saved}");
    session
}

/// What a visitor of this address gets: the status, how long it may be kept and when to try again.
pub(super) async fn visit(
    router: &Router,
    ip: [u8; 4],
    method: &str,
    uri: &str,
) -> (u16, String, bool) {
    let lead = json!({
        "submission_id": Uuid::now_v7(), "name": "Lia Exemplo", "whatsapp": "+5562900000009",
        "property_code": "IM-0042", "page_url": "http://localhost:3000/corretor/ana-exemplo",
        "consent": true, "consent_version": 1,
    });
    let body = match method {
        "POST" => Body::from(lead.to_string()),
        _ => Body::empty(),
    };
    let request = Request::builder().method(method).uri(uri);
    let request = request
        .header(header::CONTENT_TYPE, "application/json")
        .header("sec-fetch-site", "same-origin");
    let mut request = request.body(body).unwrap();
    let peer = ConnectInfo(SocketAddr::from((ip, 4000)));
    request.extensions_mut().insert(peer);
    let response = router.clone().oneshot(request).await.unwrap();
    let kept = response.headers()[header::CACHE_CONTROL].to_str().unwrap();
    (
        response.status().as_u16(),
        kept.to_string(),
        response.headers().contains_key(header::RETRY_AFTER),
    )
}

#[tokio::test]
async fn with_the_switch_off_no_route_of_a_site_exists() {
    let pool = unreachable_pool();
    let off = SitesContext {
        switches: SiteSwitches::default(),
        ..context(&pool, &Arc::default(), [])
    };
    let paths = ::sites::ApiDoc::openapi().paths.paths;
    assert!(!paths.is_empty());
    for router in [router_of(&pool, None), router_of(&pool, Some(off))] {
        let unknown = call(&router, "", "GET", "/api/nope", json!({})).await;
        assert_eq!(unknown.0, 404);
        for path in paths.keys() {
            for method in ["GET", "POST", "PUT", "DELETE"] {
                let uri = assistant_locks::with_ids(&format!("/api{path}"));
                let answer = call(&router, "", method, &uri, json!({})).await;
                assert_eq!(answer, unknown, "{method} {path}");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_limit_of_an_address_comes_before_anything_of_a_request_for_contact(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let ports = Arc::<Ports>::default();
    let router = router_of(&app, Some(context(&app, &ports, [ana.workspace_id])));
    open_site(&router, &ana, "ana-exemplo").await;
    ports.questions.lock().unwrap().clear();
    let leads = "/api/public/sites/ana-exemplo/leads";
    let one = [192, 0, 2, 1];

    for _ in 0..120 {
        assert_eq!(visit(&router, one, "POST", leads).await.0, 202);
    }
    let all = |ports: &Ports| ["broker", "listing", "lead"].map(|question| ports.count(question));
    assert_eq!(all(&ports), [120; 3]);

    let refused = (429, "no-store".to_string(), true);
    let nobody = "/api/public/sites/ninguem";
    let of_nobody = "/api/public/sites/ninguem/leads";
    for uri in [leads, of_nobody] {
        assert_eq!(visit(&router, one, "POST", uri).await, refused, "{uri}");
    }
    // Who only reads has another count, and one of a site that does not exist gives nothing away.
    for _ in 0..240 {
        assert_eq!(visit(&router, one, "GET", nobody).await.0, 404);
    }
    ports.questions.lock().unwrap().clear();
    for (method, uri) in [
        ("GET", "/api/public/sites/ana-exemplo"),
        ("GET", "/api/public/sites/ana-exemplo/listings"),
        ("GET", "/api/public/sites/ana-exemplo/resolution?path=/"),
        ("GET", nobody),
        ("POST", leads),
        ("POST", of_nobody),
    ] {
        let answer = visit(&router, one, method, uri).await;
        assert_eq!(answer, refused, "{method} {uri}");
    }
    assert_eq!(all(&ports), [0; 3]);

    // The photos have a count of their own, and another address has its own three.
    assert_eq!(visit(&router, one, "GET", PHOTO).await.0, 404);
    let other = [192, 0, 2, 2];
    assert_eq!(visit(&router, other, "GET", nobody).await.0, 404);
    assert_eq!(visit(&router, other, "POST", leads).await.0, 202);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn only_a_photo_that_was_found_may_be_kept_and_each_address_has_600_a_minute(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let ports = Arc::<Ports>::default();
    let router = router_of(&app, Some(context(&app, &ports, [ana.workspace_id])));
    open_site(&router, &ana, "ana-exemplo").await;
    let one = [192, 0, 2, 1];
    let kept = async |uri: &str| {
        let (status, kept, _) = visit(&router, one, "GET", uri).await;
        (status, kept)
    };

    assert_eq!(kept(PHOTO).await, (404, "no-store".into()));
    *ports.account_of_the_photo.lock().unwrap() = Some(ana.workspace_id);
    assert_eq!(kept(PHOTO).await, (200, "public, max-age=3600".into()));
    let portrait = PHOTO.replace("photos", "portraits");
    assert_eq!(kept(&portrait).await, (404, "no-store".into()));
    let page = kept("/api/public/sites/ana-exemplo").await;
    assert_eq!(page, (200, "no-store".into()));

    for _ in 3..600 {
        assert_eq!(kept(PHOTO).await.0, 200);
    }
    let asked = ports.count("photo");
    for uri in [PHOTO, &portrait] {
        let refused = visit(&router, one, "GET", uri).await;
        assert_eq!(refused, (429, "no-store".into(), true), "{uri}");
    }
    assert_eq!(ports.count("photo"), asked);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn nobody_else_ever_gets_the_address_of_an_erased_account(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let context = context(&app, &Arc::default(), [ana.workspace_id, bia.workspace_id]);
    let storage = context.storage.clone();
    let router = router_of(&app, Some(context));
    let of_ana = open_site(&router, &ana, "ana-antiga").await;
    let body = json!({ "address": "ana-exemplo", "version": 2 });
    let (status, body) = call(&router, &of_ana, "PUT", "/api/site/address", body).await;
    assert_eq!(status, 200, "{body}");
    let of_bia = open_site(&router, &bia, "bia-exemplo").await;
    let addresses = ["ana-antiga", "ana-exemplo"];
    for person in [&ana, &bia] {
        let photo = storage.put(
            person.workspace_id,
            "site-portraits/x/160.webp",
            vec![1],
            "image/webp",
        );
        photo.await.unwrap();
    }
    let deliver = "UPDATE kernel.outbox SET processed_at = now()";
    let photos_of = async |person: &Person| {
        let photos = storage.list(person.workspace_id, "site-portraits").await;
        photos.unwrap().len()
    };
    let stored = async || -> (i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM sites.sites), (SELECT count(*) FROM sites.addresses), \
             (SELECT count(*) FROM sites.retired_addresses)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let erase_site = async |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        erase_site::run(&args, &pool, &encryption(), storage.as_ref()).await
    };
    let account = ana.workspace_id.to_string();
    let refused = async |args: &[&str], reason: &str| {
        let error = erase_site(args).await.unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
        assert_eq!(stored().await, (2, 3, 0), "{reason}");
        assert_eq!(photos_of(&ana).await, 1, "{reason}");
    };

    refused(&[], "usage").await;
    refused(&[&account, "x"], "usage").await;
    refused(&["ana-exemplo"], "is not an id").await;
    refused(&[&account], "no closed account").await;
    run_script(&pool, script("close", &ana, "now"))
        .await
        .unwrap();
    refused(&[&account], "still waits").await;
    run_script(&pool, script("reopen", &ana, "now"))
        .await
        .unwrap();
    refused(&[&account], "no closed account").await;
    run_script(&pool, script("close", &ana, ASKED))
        .await
        .unwrap();
    let suspend = |at: &str| {
        let sql = format!("UPDATE auth.workspaces SET suspended_at = {at} WHERE id = '{account}'");
        run_script(&pool, sql)
    };
    suspend("now()").await.unwrap();
    refused(&[&account], "is suspended").await;
    suspend("NULL").await.unwrap();

    // Closed, the account still holds its addresses, and nothing of it is erased before them.
    sqlx::query(deliver).execute(&pool).await.unwrap();
    let error = run_script(&pool, script("erase", &ana, ASKED)).await;
    let error = error.unwrap_err();
    let said = error.split("nothing changed: ").nth(1);
    let said = said.unwrap_or_default();
    assert!(said.starts_with("the account has a site"), "{error}");
    assert_eq!(stored().await, (2, 3, 0));
    let name: String = sqlx::query_scalar("SELECT name FROM auth.workspaces WHERE id = $1")
        .bind(ana.workspace_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "Imobiliária Inventada");

    let said = erase_site(&[&account]).await.unwrap();
    assert!(said.contains("2 addresses"), "{said}");
    assert_eq!(stored().await, (1, 1, 2));
    assert_eq!((photos_of(&ana).await, photos_of(&bia).await), (0, 1));
    // A template of the account is of its site too, even without one.
    let template = "INSERT INTO sites.templates VALUES (gen_random_uuid(), $1, 'Da Ana', \
         '{\"format\": 1, \"accent\": \"blue\"}', 1, now(), now())";
    for workspace_id in [ana.workspace_id, bia.workspace_id] {
        let insert = sqlx::query(template).bind(workspace_id);
        insert.execute(&pool).await.unwrap();
    }
    let refused = run_script(&pool, script("erase", &ana, ASKED)).await;
    assert!(refused.unwrap_err().contains("the account has a site"));
    erase_site(&[&account]).await.unwrap();
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT workspace_id FROM sites.templates")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [bia.workspace_id]);
    run_script(&pool, script("erase", &ana, ASKED))
        .await
        .unwrap();
    // Also when it is run again, and nothing of what stays says whose the address was.
    erase_site(&[&account]).await.unwrap();
    assert_eq!(stored().await, (1, 1, 2));

    let (_, own) = get_as(&router, &of_bia, "/api/site").await;
    let version = &own["data"]["version"];
    for address in addresses {
        let uri = format!("/api/public/sites/{address}");
        assert_eq!(get_as(&router, "", &uri).await.0, 404, "{address}");
        let uri = format!("/api/site/address-availability?address={address}");
        let (_, free) = get_as(&router, &of_bia, &uri).await;
        assert_eq!(free["data"]["is_available"], false, "{address}: {free}");
        let body = json!({ "address": address, "version": version });
        let (status, body) = call(&router, &of_bia, "PUT", "/api/site/address", body).await;
        assert!((400..500).contains(&status), "{address}: {status} {body}");
    }
    let (_, own) = get_as(&router, &of_bia, "/api/site").await;
    assert_eq!(own["data"]["address"], "bia-exemplo", "{own}");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn after_a_restore_a_lost_address_is_of_nobody_and_the_site_says_why_it_is_off(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let bia = Person::ana(&pool).await;
    let ports = Arc::<Ports>::default();
    let router = router_of(&app, Some(context(&app, &ports, [bia.workspace_id])));
    open_site(&router, &bia, "bia-exemplo").await;
    let session = bia.sign_in(&router).await;
    let mine = async || get_as(&router, &session, "/api/site").await.1["data"].clone();
    assert_eq!(mine().await["off_reason"], json!(null));

    let before = "ana-perdida\nbia-exemplo\n";
    let said = erase_site::reserve(before, &pool, &encryption()).await;
    assert!(said.unwrap().starts_with("RESERVED: 1 "));
    let body = json!({ "address": "ana-perdida", "version": mine().await["version"] });
    let (status, body) = call(&router, &session, "PUT", "/api/site/address", body).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(mine().await["address"], "bia-exemplo");

    run_script(
        &pool,
        super::restore::close_what_nobody_can_check().to_string(),
    )
    .await
    .unwrap();
    let off = mine().await;
    assert_eq!(
        (&off["state"], &off["off_reason"]),
        (&json!("off"), &json!("restore"))
    );
    let turn = async |is_on: bool| {
        let body = json!({ "is_on": is_on, "version": mine().await["version"] });
        let (status, saved) = call(&router, &session, "PUT", "/api/site/state", body).await;
        assert_eq!(status, 200, "{saved}");
        saved["data"]["off_reason"].clone()
    };
    assert_eq!(turn(false).await, "restore");
    assert_eq!(turn(true).await, json!(null));
    assert_eq!(turn(false).await, "broker");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_gives_each_address_to_the_account_that_had_it_and_to_nobody_else(
    pool: PgPool,
) {
    use super::restore::{command_between, empty_database, run};
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let ports = Arc::<Ports>::default();
    let own = [ana.workspace_id, bia.workspace_id];
    let router = router_of(&app, Some(context(&app, &ports, own)));
    let of_ana = open_site(&router, &ana, "ana-antiga").await;
    let of_bia = bia.sign_in(&router).await;

    // After the copy: Ana changed her address, Bia made a site, and an account that is lost made another.
    let (name, before) = empty_database(&pool).await;
    crate::migrate(&before).await.unwrap();
    let site = "INSERT INTO sites.sites (id, workspace_id, user_id, is_on, accent, headline, turned_on_at, version, \
                created_at, updated_at) VALUES ($1, $1, $2, true, 'blue', 'Nova', now(), 7, now(), now())";
    let address = "INSERT INTO sites.addresses VALUES ($1, $2, $2, $3, now())";
    let lost = Uuid::now_v7();
    for (account, user, addresses) in [
        (ana.workspace_id, ana.user_id, ["ana-antiga", "ana-nova"]),
        (bia.workspace_id, bia.user_id, ["bia-antiga", "bia-nova"]),
        (lost, lost, ["caio-antigo", "caio-perdido"]),
    ] {
        let insert = sqlx::query(site).bind(account).bind(user);
        insert.execute(&before).await.unwrap();
        for (text, is_current) in addresses.into_iter().zip([false, true]) {
            let insert = sqlx::query(address)
                .bind(text)
                .bind(account)
                .bind(is_current);
            insert.execute(&before).await.unwrap();
        }
    }
    let erased = erase_site::reserve("dora-apagada", &before, &encryption()).await;
    assert!(erased.unwrap().starts_with("RESERVED: 1 "));

    let list = command_between("SELECT format('INSERT INTO sites.sites ", "\nSQL");
    let texts = async |pool: &PgPool, sql: &str| -> Vec<String> {
        let rows = run(pool, sql).await;
        rows.iter().map(|row| row.get(0)).collect()
    };
    let commands = texts(&before, list).await.join("\n");
    let every = texts(&before, "SELECT address FROM sites.addresses").await;
    let every = every.join("\n");
    let kept = "SELECT concat_ws(' ', a.address, a.is_current, s.is_on, s.off_reason) FROM sites.addresses a \
                JOIN sites.sites s ON s.id = a.site_id ORDER BY 1";
    for reserved in ["RESERVED: 2 ", "RESERVED: 0 "] {
        let shown = texts(&pool, &commands).await;
        let of_a_lost_account = "address of a lost account";
        assert_eq!(shown, [of_a_lost_account, of_a_lost_account, "CHECKED"]);
        let said = erase_site::reserve(&every, &pool, &encryption()).await;
        assert!(said.unwrap().starts_with(reserved));
        assert_eq!(
            texts(&pool, kept).await,
            [
                "ana-antiga t t",
                "ana-nova f t",
                "bia-antiga f f restore",
                "bia-nova t f restore"
            ]
        );
    }

    let choose = async |session: &str, address: &str| {
        let (_, own) = get_as(&router, session, "/api/site").await;
        let body = json!({ "address": address, "version": own["data"]["version"] });
        call(&router, session, "PUT", "/api/site/address", body)
            .await
            .0
    };
    for address in ["bia-antiga", "caio-antigo", "caio-perdido", "dora-apagada"] {
        assert_eq!(choose(&of_ana, address).await, 409, "{address}");
    }
    for address in ["ana-antiga", "ana-nova", "caio-perdido", "dora-apagada"] {
        assert_eq!(choose(&of_bia, address).await, 409, "{address}");
    }
    assert_eq!(choose(&of_ana, "ana-nova").await, 200);
    assert_eq!(choose(&of_bia, "bia-antiga").await, 200);
    app.close().await;
    before.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}
