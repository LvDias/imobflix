//! docs/product/account-export.md: who asks, what is inside, and when the file goes.

use std::io::{Cursor, Read};

use shared_kernel::Storage;
use time::{Duration as Span, OffsetDateTime};
use zip::ZipArchive;

use super::customer_ownership::{agency, register};
use super::*;
use crate::account_sheets::SheetsOfModules;

const URI: &str = "/api/account-export";
const DOWNLOAD: &str = "/api/account-export/download";

fn password() -> Value {
    json!({ "current_password": PASSWORD })
}

struct Scene {
    app: PgPool,
    storage: Arc<InMemoryStorage>,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        Self {
            app: app_role_pool(pool).await,
            storage: Arc::new(InMemoryStorage::default()),
        }
    }

    fn context(&self, account_export_enabled: bool) -> AuthContext {
        AuthContext::new(
            self.app.clone(),
            AuthConfig {
                account_export_enabled,
                ..auth_config()
            },
            Arc::new(InMemoryEmailGateway::default()),
            Arc::new(InMemoryWhatsAppGateway::default()),
            self.storage.clone(),
        )
        .with_manager_guard(Arc::new(ManagersOfAccount))
    }

    fn router(&self, account_export_enabled: bool) -> Router {
        let auth = self.context(account_export_enabled);
        let customers = customers_context(&self.app, &auth);
        showing_the_active_account(http::router(
            self.app.clone(),
            auth,
            customers,
            assistant_on(),
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        ))
    }

    async fn prepare(&self, account_export_enabled: bool, now: OffsetDateTime) {
        let context = self.context(account_export_enabled);
        let sheets = Arc::new(SheetsOfModules {
            pool: self.app.clone(),
            encryption: customers_context(&self.app, &context).encryption,
        });
        while auth::prepare_next_account_export(&context, sheets.clone(), now)
            .await
            .unwrap()
        {}
    }

    async fn stored(&self, account: Uuid) -> usize {
        let files = self.storage.list(account, "account-exports").await;
        files.unwrap().len()
    }

    /// Asked and ready.
    async fn ready(&self, router: &Router, session: &str) {
        let (status, answer) = call(router, session, "POST", URI, password()).await;
        assert_eq!(status, 202, "{answer}");
        self.prepare(true, clock::now()).await;
        assert_eq!(status_of(router, session).await, "ready");
    }
}

async fn status_of(router: &Router, session: &str) -> Value {
    let (status, answer) = call(router, session, "GET", URI, Value::Null).await;
    assert_eq!(status, 200, "{answer}");
    answer["data"]["file"]["status"].clone()
}

async fn download(router: &Router, session: &str) -> Vec<(String, String)> {
    let request = Request::post(DOWNLOAD)
        .header(header::COOKIE, session)
        .header(header::CONTENT_TYPE, "application/json")
        .header("sec-fetch-site", "same-origin")
        .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4000))))
        .body(Body::from(password().to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let headers = response.headers().clone();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("no-store")
    );
    assert_eq!(
        headers[header::CONTENT_DISPOSITION],
        "attachment; filename=\"clientes-e-negocios-imobflix.zip\""
    );
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let files = (0..archive.len()).map(|index| {
        let mut file = archive.by_index(index).unwrap();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        (file.name().unwrap().to_string(), text)
    });
    files.collect()
}

async fn ask_to_erase(pool: &PgPool, contact: Uuid) {
    sqlx::query(
        "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
         requested_by_member_id, requested_by_user_id, reason, created_at, contest_until) \
         SELECT gen_random_uuid(), workspace_id, id, 'contact', gen_random_uuid(), gen_random_uuid(), \
         gen_random_uuid(), 'Pediu', now(), current_date + 7 FROM customers.contacts WHERE id = $1",
    )
    .bind(contact)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_holder_asks_waits_and_opens_only_their_account_until_the_file_goes(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let router = scene.router(true);
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    register(&router, &of_ana, "=Eva Reservada", None).await;
    let asked = register(&router, &of_ana, "Pediu Reservado", None).await;
    ask_to_erase(&pool, asked).await;
    // Right before the file starts to be read, it would end the file.
    sqlx::query("UPDATE customers.erasure_requests SET created_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    register(&router, &of_bia, "Lia Alheia", None).await;

    let me = call(&router, &of_ana, "GET", "/api/me", Value::Null)
        .await
        .1;
    assert_eq!(me["data"]["account_export_enabled"], true);
    let wrong = json!({ "current_password": "outra senha qualquer" });
    let refused = call(&router, &of_ana, "POST", URI, wrong.clone()).await;
    assert_eq!(refused.0, 422, "{}", refused.1);
    assert_eq!(status_of(&router, &of_ana).await, Value::Null);

    let both = tokio::join!(
        call(&router, &of_ana, "POST", URI, password()),
        call(&router, &of_ana, "POST", URI, password())
    );
    let mut statuses = [both.0.0, both.1.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [202, 409]);
    assert_eq!(status_of(&router, &of_ana).await, "preparing");
    let early = call(&router, &of_ana, "POST", DOWNLOAD, password()).await;
    assert_eq!(early.0, 409, "{}", early.1);

    scene.prepare(true, clock::now()).await;
    assert_eq!(status_of(&router, &of_ana).await, "ready");
    assert_eq!(scene.stored(ana.workspace_id).await, 1);
    let refused = call(&router, &of_ana, "POST", DOWNLOAD, wrong).await;
    assert_eq!(refused.0, 422, "{}", refused.1);
    let of_another = call(&router, &of_bia, "POST", DOWNLOAD, password()).await;
    assert_eq!(of_another.0, 409, "{}", of_another.1);

    let files = download(&router, &of_ana).await;
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["LEIA-ME.txt", "clientes.csv", "negocios.csv"]);
    assert!(files[0].1.contains("1 cliente ficou de fora"));
    assert!(files[1].1.contains("\"'=Eva Reservada\""));
    let everything = format!("{files:?}");
    for hidden in ["Pediu Reservado", "Lia Alheia"] {
        assert!(!everything.contains(hidden), "{hidden}");
    }

    let told: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth.notices WHERE kind = 'account_export_requested' AND user_id = $1",
    )
    .bind(ana.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(told, 1);
    dispatch_all(&pool).await;
    let audited = call(&router, &of_ana, "GET", "/api/audit-records", Value::Null).await;
    let audited = audited.1["data"].as_array().unwrap().clone();
    let of_exports: Vec<&Value> = audited
        .iter()
        .filter(|record| record.to_string().contains("\"account_export\""))
        .collect();
    assert_eq!(of_exports.len(), 2, "{audited:?}");

    scene.prepare(true, clock::now() + Span::hours(25)).await;
    assert_eq!(scene.stored(ana.workspace_id).await, 0);
    assert_eq!(status_of(&router, &of_ana).await, "gone");
    let late = call(&router, &of_ana, "POST", DOWNLOAD, password()).await;
    assert_eq!(late.0, 409, "{}", late.1);

    scene.ready(&router, &of_ana).await;
    let (status, third) = call(&router, &of_ana, "POST", URI, password()).await;
    assert_eq!(status, 429, "{third}");
    assert_eq!(third["error"]["code"], "account_export_limit");
}

#[sqlx::test(migrations = false)]
async fn only_the_holder_of_an_individual_account(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let router = scene.router(true);
    let (_, [owner_of_agency, _, _]) = agency(&pool).await;
    let (email, phone) = ("dora@example.com", "+5562900000009");
    let member = Person::insert(&pool, email, phone, "52998224725", "admin").await;
    for person in [owner_of_agency, member] {
        let session = person.sign_in(&router).await;
        let me = call(&router, &session, "GET", "/api/me", Value::Null).await;
        assert!(me.1["data"].get("account_export_enabled").is_none());
        for (method, uri) in [("GET", URI), ("POST", URI), ("POST", DOWNLOAD)] {
            let (status, answer) = call(&router, &session, method, uri, password()).await;
            assert_eq!(status, 403, "{method} {uri} {answer}");
        }
    }
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.account_exports")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrations = false)]
async fn a_customer_who_asks_to_be_erased_ends_the_file(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let router = scene.router(true);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let contact = register(&router, &session, "Eva Reservada", None).await;
    scene.ready(&router, &session).await;

    ask_to_erase(&pool, contact).await;

    let (status, answer) = call(&router, &session, "POST", DOWNLOAD, password()).await;
    assert_eq!(status, 409, "{answer}");
    assert_eq!(status_of(&router, &session).await, "gone");
    scene.prepare(true, clock::now()).await;
    assert_eq!(scene.stored(ana.workspace_id).await, 0);

    // Nobody comes for the one of Bia, and it goes too.
    let bia = Person::bia(&pool, "owner").await;
    let of_bia = bia.sign_in(&router).await;
    let contact = register(&router, &of_bia, "Lia Reservada", None).await;
    scene.ready(&router, &of_bia).await;
    ask_to_erase(&pool, contact).await;
    scene.prepare(true, clock::now()).await;
    assert_eq!(scene.stored(bia.workspace_id).await, 0);
    assert_eq!(status_of(&router, &of_bia).await, "gone");
}

/// The API stopped in the middle of an attempt.
#[sqlx::test(migrations = false)]
async fn an_attempt_left_in_the_middle_is_taken_up_and_the_last_one_ends(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let router = scene.router(true);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    for (attempts, minutes, status, stored) in [
        (1, 19, "preparing", 0),
        (1, 21, "ready", 1),
        (3, 21, "failed", 0),
    ] {
        sqlx::query("DELETE FROM auth.account_exports")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO auth.account_exports (id, workspace_id, user_id, status, attempts, asked_at, started_at) \
             VALUES (gen_random_uuid(), $1, $2, 'building', $3, now(), now() - make_interval(mins => $4))",
        )
        .bind(ana.workspace_id)
        .bind(ana.user_id)
        .bind(attempts)
        .bind(minutes)
        .execute(&pool)
        .await
        .unwrap();
        let before = scene.stored(ana.workspace_id).await;
        scene.prepare(true, clock::now()).await;
        assert_eq!(status_of(&router, &session).await, status, "{attempts}");
        assert_eq!(scene.stored(ana.workspace_id).await - before, stored);
    }
}

#[sqlx::test(migrations = false)]
async fn a_suspended_account_loses_the_file_and_the_request(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let router = scene.router(true);
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let session = ana.sign_in(&router).await;
    scene.ready(&router, &session).await;
    let of_bia = bia.sign_in(&router).await;
    let asked = call(&router, &of_bia, "POST", URI, password()).await;
    assert_eq!(asked.0, 202, "{}", asked.1);

    sqlx::query("UPDATE auth.workspaces SET suspended_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let me = call(&router, &session, "GET", "/api/me", Value::Null).await;
    assert!(me.1["data"].get("account_export_enabled").is_none());
    // The first pass takes away the one of Ana, asked before, and claims the one of Bia, which never becomes ready.
    scene.prepare(true, clock::now()).await;

    for person in [&ana, &bia] {
        assert_eq!(scene.stored(person.workspace_id).await, 0);
    }
    let left: Vec<String> =
        sqlx::query_scalar("SELECT status FROM auth.account_exports ORDER BY asked_at")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(left, ["removed", "failed"]);
}

#[sqlx::test(migrations = false)]
async fn turned_off_nothing_shows_answers_or_stays(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ana = Person::ana(&pool).await;
    let on = scene.router(true);
    let session = ana.sign_in(&on).await;
    scene.ready(&on, &session).await;

    let off = scene.router(false);
    let me = call(&off, &session, "GET", "/api/me", Value::Null).await;
    assert!(me.1["data"].get("account_export_enabled").is_none());
    for (method, uri) in [("GET", URI), ("POST", URI), ("POST", DOWNLOAD)] {
        let (status, answer) = call(&off, &session, method, uri, password()).await;
        assert_eq!(status, 404, "{method} {uri} {answer}");
    }
    scene.prepare(false, clock::now()).await;
    assert_eq!(scene.stored(ana.workspace_id).await, 0);
}
