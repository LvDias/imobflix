use std::collections::BTreeSet;

use auth::CreciCheckAnswer;

use super::account_closure::{ASKED, script};
use super::platform_team::{ask, enter_the_team};
use super::platform_team_script::{block, with};
use super::restore::{KEEP, empty_database, run};
use super::uploads::upload;
use super::*;

const GUIDE: &str = include_str!("../../../../docs/ops/creci-check.md");
const TEAM: &str = include_str!("../../../../docs/ops/platform-team.md");
const LIST: &str = "/api/platform/creci-checks?list=waiting";
const CASE: &str = "/api/platform/creci-checks/{user_id}";
/// One pixel, which the real cleaner opens.
const PNG: &[u8] =
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\
    \0\0\0\nIDAT\x78\x9c\x63\0\x01\0\0\x05\0\x01\x0d\x0a\x2d\xb4\0\0\0\0IEND\xae\x42\x60\x82";

/// Ana, in her profile.
struct Broker<'a> {
    router: &'a Router,
    session: String,
}

impl<'a> Broker<'a> {
    /// With all that a request needs.
    async fn new(router: &'a Router, person: &Person) -> Self {
        let session = person.sign_in(router).await;
        let broker = Self { router, session };
        let identification = json!({
            "version": 0, "full_name": "Ana Exemplo", "professional_name": "Ana Imóveis",
            "document": { "type": "cpf", "value": "52998224725" }
        });
        broker.save("identification", identification).await;
        broker.save_number("12345").await;
        for file in ["photo", "creci-card"] {
            let uri = format!("/api/profile/{file}");
            let sent = upload(router, &broker.session, ("PUT", &uri), PNG.to_vec()).await;
            assert_eq!(sent.0, 200, "{file}");
        }
        broker
    }

    async fn save(&self, step: &str, body: Value) {
        let uri = format!("/api/profile/{step}");
        send(self.router, "PUT", &uri, &self.session, body).await;
    }

    async fn profile(&self) -> Value {
        let (status, mut body) = get_as(self.router, &self.session, "/api/profile").await;
        assert_eq!(status, StatusCode::OK);
        body["data"].take()
    }

    async fn save_number(&self, number: &str) {
        let profile = self.profile().await;
        let creci = json!({
            "version": profile["steps"][1]["version"], "number": number, "state": "GO",
            "type": "individual", "status": "active"
        });
        self.save("creci", creci).await;
    }

    /// The only place that says which versions the screen showed.
    async fn ask(&self) {
        let profile = self.profile().await;
        let body = json!({
            "identification_version": profile["steps"][0]["version"],
            "creci_version": profile["steps"][1]["version"],
            "consent_version": 1
        });
        let uri = "/api/profile/creci-check-requests";
        send(self.router, "POST", uri, &self.session, body).await;
    }

    async fn check(&self) -> Value {
        self.profile().await["creci_check"].take()
    }

    /// The state, and whether what depends on the check is off.
    async fn state(&self) -> (String, bool) {
        let check = self.check().await;
        let state = check["state"].as_str().unwrap().to_string();
        (state, check["is_barred"].as_bool().unwrap())
    }
}

/// Somebody of our team with a case open, and each route that they used.
struct Team<'a> {
    router: &'a Router,
    session: String,
    person: Uuid,
    used: Mutex<BTreeSet<(String, String)>>,
}

impl<'a> Team<'a> {
    async fn enter(pool: &PgPool, router: &'a Router, team: &Person, person: Uuid) -> Self {
        let session = enter_the_team(pool, router, team).await;
        let entered = ("POST".to_string(), "/api/platform/entries".to_string());
        Self {
            router,
            session,
            person,
            used: Mutex::new([entered].into()),
        }
    }

    async fn send(&self, method: &str, uri: &str, body: Value) -> (u16, Vec<u8>) {
        let route = uri.split('?').next().unwrap();
        let used = (method.to_string(), route.to_string());
        self.used.lock().unwrap().insert(used);
        let uri = uri.replace("{user_id}", &self.person.to_string());
        let (session, body) = (&self.session, body.to_string());
        let (status, _, bytes) =
            ask(self.router, session, "same-origin", method, &uri, &body).await;
        (status, bytes)
    }

    async fn read(&self, uri: &str) -> Value {
        let (status, bytes) = self.send("GET", uri, Value::Null).await;
        assert_eq!(status, 200, "{uri}");
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn decide(&self, decision: &str, body: Value) -> u16 {
        let uri = format!("{CASE}/{decision}");
        self.send("POST", &uri, body).await.0
    }

    async fn open_card(&self) {
        let uri = format!("{CASE}/card-views");
        let (status, photo) = self.send("POST", &uri, json!({})).await;
        assert_eq!(status, 200);
        assert_is_clean(&photo);
    }

    async fn approval(&self) -> Value {
        let case = self.read(CASE).await["data"].take();
        assert_eq!(case["is_card_opened"], true);
        json!({
            "version": case["version"], "source": "council_search", "confirms_registration": true,
            "confirms_name": true, "confirms_active": true, "confirms_card": true,
            "same_number": case["same_number"]
        })
    }
}

/// WebP, and what was sent is a PNG.
fn assert_is_clean(photo: &[u8]) {
    assert!(photo.starts_with(b"RIFF") && photo[8..].starts_with(b"WEBP"));
}

/// What the site and the others are told.
async fn is_checked(auth: &AuthContext, person: &Person) -> bool {
    match auth.creci_check(person.user_id).await.unwrap() {
        CreciCheckAnswer::Checked { .. } => true,
        CreciCheckAnswer::Barred => false,
        CreciCheckAnswer::NotChecked => panic!("neither checked nor barred"),
    }
}

/// Criterion 42 and what comes after it. Only the storage and the e-mail are not the real ones.
#[sqlx::test(migrations = false)]
async fn a_check_goes_from_the_request_to_the_suspension_with_the_role_of_the_api(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let router = router_with(app.clone(), emails.clone(), whatsapp.clone());
    let auth = auth_context(app.clone(), emails.clone(), whatsapp);
    let ana = Person::ana(&pool).await;
    let bruno = Person::bia(&pool, "owner").await;
    let broker = Broker::new(&router, &ana).await;
    broker.ask().await;
    assert_eq!(broker.state().await, ("waiting".to_string(), false));

    let team = Team::enter(&pool, &router, &bruno, ana.user_id).await;
    let entry = team.read("/api/platform/entry").await;
    assert!(entry["data"]["entered_until"].is_string());
    let list = team.read(LIST).await;
    assert_eq!(list["counts"], json!({ "waiting": 1, "due": 0 }));
    assert_eq!(list["data"][0]["user_id"], json!(ana.user_id));
    let photo = format!("{CASE}/photo");
    let (status, photo) = team.send("GET", &photo, Value::Null).await;
    assert_eq!(status, 200);
    assert_is_clean(&photo);
    team.open_card().await;
    let approval = team.approval().await;
    assert_eq!(team.decide("approval", approval).await, 204);
    let search = "/api/platform/creci-checks/search?state=GO&number=012.345";
    let found = team.read(search).await;
    assert_eq!(found["data"][0]["user_id"], json!(ana.user_id));

    assert_eq!(broker.state().await, ("checked".to_string(), false));
    let check = broker.check().await;
    let events = check["history"].as_array().unwrap().iter();
    let events: Vec<&str> = events.map(|line| line["event"].as_str().unwrap()).collect();
    assert_eq!(events, ["approved", "card_opened", "asked"]);
    assert!(!check.to_string().contains(&bruno.user_id.to_string()));
    assert!(is_checked(&auth, &ana).await);
    let all_sent = async {
        for _ in 0..1_000 {
            let left = sqlx::query_scalar("SELECT count(*) FROM auth.notices");
            let left: i64 = left.fetch_one(&pool).await.unwrap();
            if left == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the notices were not sent");
    };
    // The routine never ends by itself.
    tokio::select! {
        () = auth::send_notices(auth.clone()) => {}
        () = all_sent => {}
    }
    let sent = emails.sent().into_iter();
    let sent: Vec<_> = sent.filter(|email| email.to == ana.email).collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].subject, "A conferência do seu CRECI terminou");
    assert!(!sent[0].text.contains("12345"), "{}", sent[0].text);

    broker.save_number("12346").await;
    assert_eq!(broker.state().await, ("data_changed".to_string(), true));
    assert!(!is_checked(&auth, &ana).await);
    broker.ask().await;
    assert_eq!(broker.state().await, ("waiting".to_string(), true));

    let version = team.read(CASE).await["data"]["version"].take();
    let refusal = json!({ "version": version, "reason": "not_found" });
    assert_eq!(team.decide("refusal", refusal).await, 204);
    assert_eq!(broker.state().await, ("refused".to_string(), true));
    assert_eq!(broker.check().await["reason"], "not_found");
    assert!(!is_checked(&auth, &ana).await);

    broker.ask().await;
    team.open_card().await;
    let approval = team.approval().await;
    assert_eq!(team.decide("approval", approval).await, 204);
    assert_eq!(broker.state().await, ("checked".to_string(), false));
    assert!(is_checked(&auth, &ana).await);
    let reported = json!({ "reason": "reported" });
    assert_eq!(team.decide("suspension", reported).await, 204);
    assert_eq!(broker.state().await, ("suspended".to_string(), true));
    assert!(!is_checked(&auth, &ana).await);

    // Every route of the area answered with the role of the API: a new one has to come here.
    let contract = contract();
    let mut routes = BTreeSet::new();
    for (path, methods) in contract["paths"].as_object().unwrap() {
        if path.starts_with("/api/platform") {
            for method in methods.as_object().unwrap().keys() {
                routes.insert((method.to_uppercase(), path.clone()));
            }
        }
    }
    assert_eq!(*team.used.lock().unwrap(), routes);
    app.close().await;
}

/// By the real script, with the case open on the screen of the team.
#[sqlx::test(migrations = false)]
async fn who_closes_the_account_leaves_the_queue_and_who_is_erased_leaves_no_record(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bruno = Person::bia(&pool, "owner").await;
    Broker::new(&router, &ana).await.ask().await;
    let team = Team::enter(&pool, &router, &bruno, ana.user_id).await;
    team.open_card().await;
    let approval = team.approval().await;
    dispatch_all(&pool).await;
    let assert_nobody = async || {
        let list = team.read(LIST).await;
        assert_eq!(list["counts"]["waiting"], 0);
        let (status, _) = team.send("GET", CASE, Value::Null).await;
        assert_eq!(status, 404);
        assert_eq!(team.decide("approval", approval.clone()).await, 404);
    };
    let records = async || -> i64 {
        sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM auth.creci_checks) + (SELECT count(*) FROM auth.creci_check_events) \
             + (SELECT count(*) FROM auth.creci_case_views)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let step = async |step: &str| {
        let done = account_closure::run(&pool, script(step, &ana, ASKED)).await;
        done.unwrap();
    };

    step("close").await;
    assert_nobody().await;
    // Changes their mind, and the request waits as it was.
    step("reopen").await;
    let list = team.read(LIST).await;
    assert_eq!(list["data"][0]["user_id"], json!(ana.user_id));

    step("close").await;
    assert!(records().await > 0);
    step("erase").await;
    assert_nobody().await;
    assert_eq!(records().await, 0);
    app.close().await;
}

/// On the people of `backup.sql`: 1 is a broker who was checked, and 3 is of our team. Its Pix key is a word that was
/// never encrypted, so no profile opens with it.
const AT_THE_BACKUP: &str = "DELETE FROM auth.recovery_codes; DELETE FROM auth.two_factors; \
    UPDATE auth.broker_profiles SET full_name = 'Pessoa 1', professional_name = 'Pessoa 1', document_type = 'cpf', \
    document = '52998224725', identification_version = 1, creci_number = '12345', creci_state = 'GO', \
    creci_type = 'individual', creci_status = 'active', creci_version = 1, pix_key_type = NULL, pix_key = NULL; \
    INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, creci_number, creci_state, \
    creci_type, decision, source, decided_at, decided_by_user_id, check_again_on, version, created_at, updated_at) \
    SELECT user_id, full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, 'approved', \
    'council_search', now(), id('u', 3), current_date + 180, 1, now(), now() FROM auth.broker_profiles; \
    INSERT INTO auth.platform_members VALUES (id('pm', 3), id('u', 3), id('t', 3), now(), NULL)";

const SINCE_THEN: &str = "UPDATE auth.platform_members SET removed_at = now(); \
    UPDATE auth.creci_checks SET decision = 'suspended', reason = 'reported', source = NULL, check_again_on = NULL, \
    barred_at = now(), version = 2";

#[sqlx::test(migrations = false)]
async fn neither_restore_opens_the_area_nor_gives_a_check_back(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let prepare = async |database: &PgPool| {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, AT_THE_BACKUP).await;
        sqlx::query("UPDATE auth.users SET password_hash = $1")
            .bind(PASSWORD_HASH)
            .execute(database)
            .await
            .unwrap();
    };
    prepare(&pool).await;
    run(&pool, SINCE_THEN).await;
    let person = async |email: &'static str| {
        let user_id = sqlx::query_scalar("SELECT id FROM auth.users WHERE email = $1");
        Person {
            email,
            user_id: user_id.bind(email).fetch_one(&pool).await.unwrap(),
            workspace_id: Uuid::nil(),
        }
    };
    let ana = person("p1@example.com").await;
    let bruno = person("p3@example.com").await;
    let off = ana.user_id.to_string();
    let team = Uuid::now_v7().to_string();
    let everybody_out = block(TEAM, "UPDATE auth.platform_members");
    let off_the_air = block(GUIDE, "auth.creci_check_events");
    let off_the_air = with(&off_the_air, &[("people", &off), ("team", &team)]);
    let complete = KEEP.replace("imobflix_before", &current);

    for (kind, steps) in [
        ("complete", vec![complete]),
        ("plain", vec![everybody_out, off_the_air]),
    ] {
        let (name, restored) = empty_database(&pool).await;
        let app = app_role_pool(&restored).await;
        prepare(&restored).await;
        let router = router(app.clone());
        let area = "/api/platform/entry";
        let before = bruno.sign_in(&router).await;
        let check = async || {
            let session = ana.sign_in(&router).await;
            let router = &router;
            Broker { router, session }.state().await
        };
        // The copy alone would give both back.
        assert_eq!(get_as(&router, &before, area).await.0, StatusCode::OK);
        assert_eq!(check().await, ("checked".to_string(), false), "{kind}");

        for step in steps {
            run(&restored, &step).await;
        }

        for session in [before, bruno.sign_in(&router).await] {
            let (status, _) = get_as(&router, &session, area).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{kind}");
        }
        assert_eq!(check().await, ("suspended".to_string(), true), "{kind}");
        app.close().await;
        restored.close().await;
        run(&pool, &format!("DROP DATABASE {name}")).await;
    }
}

#[sqlx::test(migrations = false)]
async fn the_guide_shows_what_each_person_of_the_team_opened(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await.user_id;
    let team = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.creci_case_views (id, user_id, team_user_id, what, session_id, occurred_at) \
         SELECT gen_random_uuid(), CASE WHEN found THEN $1 END, $2, what, $2, now() - days * interval '1 day' \
         FROM (VALUES (true, 'case', 0), (true, 'case', 30), (true, 'case', 32), (true, 'search', 1), \
         (false, 'search', 1)) AS opened (found, what, days)",
    )
    .bind(ana)
    .bind(team)
    .execute(&pool)
    .await
    .unwrap();
    let guide = block(GUIDE, "auth.creci_case_views");

    let shown: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(guide))
        .fetch_all(&pool)
        .await
        .unwrap();

    let line = |opened: &str, times, people| (team, opened.to_string(), times, people);
    let expected = [
        line("case", 2, 1),
        line("nobody", 1, 0),
        line("search", 1, 1),
    ];
    assert_eq!(shown, expected);
}
