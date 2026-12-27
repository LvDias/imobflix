use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, header};
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{InMemoryStorage, SignedInUser, Storage, UseCaseError};
use sqlx::PgPool;
use time::Duration;
use tokio::sync::Notify;
use tower::ServiceExt;
use uuid::Uuid;

use super::platform_router;
use crate::application::ports::PhotoCleaner;
use crate::application::ports::fakes::{FakePhotoCleaner, FakePlatformAccess};
use crate::context::AuthContext;
use crate::enterprise::value_objects::{RateLimit, Role};
use crate::test_support::{
    context, insert_member, insert_user, insert_workspace, wait_for_a_blocked_query,
};

const PROFILE: &str = "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, \
    photo_workspace_id, photo_key, identification_version, creci_number, creci_state, creci_type, creci_status, \
    creci_card_workspace_id, creci_card_key, agency, position, creci_version, zip_code, street, district, city, phones, \
    website, presentation, bank_name, pix_key_type, pix_key, created_at, updated_at) \
    VALUES ($1, 'Ana Exemplo da Silva', 'Ana Exemplo', 'cpf', '52998224725', $2, 'marca-photo', 1, $3, 'GO', \
    'individual', 'active', $2, 'marca-card', 'marca-agency', 'marca-position', 1, 'marca-zip', 'marca-street', \
    'marca-district', 'marca-city', '{marca-phone}', 'marca-site', 'marca-text', 'marca-bank', 'random', 'marca-pix', \
    now(), now())";

/// As the request of the broker does it: the copy of now, one version ahead, barred when an approval ended.
const ASK: &str = "INSERT INTO auth.creci_checks AS c (user_id, full_name, professional_name, document_type, document, \
    creci_number, creci_state, creci_type, card_workspace_id, card_key, asked_at, version, created_at, updated_at) \
    SELECT user_id, full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, \
    creci_card_workspace_id, creci_card_key, now() - $2 * interval '1 minute', 1, now(), now() \
    FROM auth.broker_profiles WHERE user_id = $1 \
    ON CONFLICT (user_id) DO UPDATE SET creci_number = excluded.creci_number, asked_at = excluded.asked_at, \
    card_workspace_id = excluded.card_workspace_id, card_key = excluded.card_key, version = c.version + 1, \
    barred_at = coalesce(c.barred_at, CASE WHEN c.decision = 'approved' THEN now() END)";

#[derive(Clone)]
struct Team {
    user: SignedInUser,
    api: Router,
}

struct Answer {
    status: u16,
    headers: HeaderMap,
    bytes: Vec<u8>,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap()
    }

    /// The status, and the field or else the code.
    fn error(&self) -> (u16, String) {
        let error = &self.json()["error"];
        let what = error["field"].as_str().or(error["code"].as_str());
        (self.status, what.unwrap().to_string())
    }
}

impl Team {
    async fn send(&self, method: &str, uri: String, body: Value) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = self.api.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        Answer {
            status: parts.status.as_u16(),
            headers: parts.headers,
            bytes: to_bytes(body, usize::MAX).await.unwrap().to_vec(),
        }
    }

    async fn get(&self, uri: &str) -> Answer {
        self.send("GET", format!("/creci-checks{uri}"), Value::Null)
            .await
    }

    async fn post(&self, person: Uuid, action: &str, body: Value) -> Answer {
        self.send("POST", format!("/creci-checks/{person}/{action}"), body)
            .await
    }

    async fn case(&self, person: Uuid) -> Value {
        let answer = self.get(&format!("/{person}")).await;
        assert_eq!(answer.status, 200);
        answer.json()["data"].clone()
    }

    async fn open_card(&self, person: Uuid) -> Answer {
        self.post(person, "card-views", json!({})).await
    }

    async fn suspend(&self, person: Uuid) -> Answer {
        let body = json!({ "reason": "reported" });
        self.post(person, "suspension", body).await
    }

    /// Opens the card and approves what the case shows.
    async fn check(&self, person: Uuid) {
        assert_eq!(self.open_card(person).await.status, 200);
        let body = approval(&self.case(person).await);
        assert_eq!(self.post(person, "approval", body).await.status, 204);
    }
}

fn approval(case: &Value) -> Value {
    json!({
        "version": case["version"],
        "source": "council_search",
        "confirms_registration": true,
        "confirms_name": true,
        "confirms_active": true,
        "confirms_card": true,
        "same_number": case["same_number"],
    })
}

fn refusal(case: &Value) -> Value {
    json!({ "version": case["version"], "reason": "not_found" })
}

struct World {
    pool: PgPool,
    context: AuthContext,
    workspace_id: Uuid,
}

impl World {
    async fn new(pool: &PgPool) -> Self {
        let workspace_id = insert_workspace(pool, "52998224725").await;
        let storage = InMemoryStorage::default();
        for key in ["marca-photo", "marca-card"] {
            let bytes = format!("stored {key}").into_bytes();
            let put = storage.put(workspace_id, key, bytes, "image/jpeg");
            put.await.unwrap();
        }
        let mut context = context(pool.clone());
        context.platform_access = Arc::new(FakePlatformAccess::Entered);
        context.photo_cleaner = Some(Arc::new(FakePhotoCleaner));
        context.storage = Arc::new(storage);
        Self {
            pool: pool.clone(),
            context,
            workspace_id,
        }
    }

    fn team(&self, user_id: Uuid) -> Team {
        let user = SignedInUser {
            user_id,
            session_id: Uuid::now_v7(),
        };
        Team {
            user,
            api: platform_router(&self.context).layer(Extension(user)),
        }
    }

    /// Of the team, with a name in the history.
    async fn bruno(&self) -> Team {
        let bruno = insert_user(&self.pool, "bruno@example.com", "62988880001").await;
        let name = "UPDATE auth.users SET name = 'Bruno Exemplo' WHERE id = $1";
        self.run(name, bruno).await;
        self.team(bruno)
    }

    async fn broker(&self, place: usize, number: &str) -> Uuid {
        let email = format!("marca{place}@example.com");
        let phone = format!("629{:08}", 10_000_000 + place);
        let person = insert_user(&self.pool, &email, &phone).await;
        sqlx::query(PROFILE)
            .bind(person)
            .bind(self.workspace_id)
            .bind(number)
            .execute(&self.pool)
            .await
            .unwrap();
        person
    }

    async fn ask(&self, person: Uuid, minutes_ago: i32) {
        sqlx::query(ASK)
            .bind(person)
            .bind(minutes_ago)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn asking(&self, place: usize, number: &str) -> Uuid {
        let person = self.broker(place, number).await;
        self.ask(person, 5).await;
        person
    }

    async fn run(&self, sql: &'static str, person: Uuid) {
        let done = sqlx::query(sql).bind(person).execute(&self.pool).await;
        assert_eq!(done.unwrap().rows_affected(), 1, "{sql}");
    }

    /// Without the looks at the card.
    async fn decisions(&self, person: Uuid) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT event FROM auth.creci_check_events WHERE user_id = $1 AND event NOT LIKE 'card_%' \
             ORDER BY occurred_at, id",
        )
        .bind(person)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// Who opened the card and in which session, within this minute.
    async fn looks(&self, person: Uuid) -> Vec<(Uuid, Uuid)> {
        sqlx::query_as(
            "SELECT team_user_id, session_id FROM auth.creci_check_events WHERE user_id = $1 AND event = 'card_opened' \
             AND abs(extract(epoch FROM now() - occurred_at)) < 60 ORDER BY occurred_at, id",
        )
        .bind(person)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// What each person of the team opened, by the order of time, and of whom.
    async fn views(&self) -> Vec<(Uuid, Uuid, String, Option<Uuid>)> {
        sqlx::query_as(
            "SELECT team_user_id, session_id, what, user_id FROM auth.creci_case_views \
             WHERE abs(extract(epoch FROM now() - occurred_at)) < 60 ORDER BY occurred_at, id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// The looks whose photo was ready to go.
    async fn shown(&self, person: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM auth.creci_check_events WHERE user_id = $1 AND event = 'card_shown'",
        )
        .bind(person)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn notices(&self, person: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM auth.notices WHERE user_id = $1 AND kind = 'creci_check_ended'",
        )
        .bind(person)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn keys(value: &Value) -> Vec<&str> {
    let keys = value.as_object().unwrap().keys();
    let mut keys: Vec<&str> = keys.map(String::as_str).collect();
    keys.sort_unstable();
    keys
}

fn people(answer: &Answer) -> Vec<Uuid> {
    assert_eq!(answer.status, 200);
    let body = answer.json();
    let rows = body["data"].as_array().unwrap().iter();
    rows.map(|row| row["user_id"].as_str().unwrap().parse().unwrap())
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn only_what_is_compared_leaves_the_area(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12.345-F").await;
    bruno.check(ana).await;
    let late = "UPDATE auth.creci_checks SET check_again_on = '2026-01-01' WHERE user_id = $1";
    world.run(late, ana).await;

    let list = bruno.get("?list=due").await;
    let search = bruno.get("/search?state=GO&number=12345F").await;
    let case = bruno.get(&format!("/{ana}")).await;
    let row = "asked_at check_again_on creci_number creci_state creci_type decided_at full_name is_own state user_id";
    assert_eq!(keys(&list.json()).join(" "), "counts data meta");
    assert_eq!(keys(&list.json()["counts"]).join(" "), "due waiting");
    assert_eq!(keys(&list.json()["data"][0]).join(" "), row);
    assert_eq!(keys(&search.json()).join(" "), "data");
    assert_eq!(keys(&search.json()["data"][0]).join(" "), row);
    let whole = case.json();
    let data = &whole["data"];
    let fields = "asked_at can_be_suspended check_again_on creci_number creci_state creci_type decided_at document \
        full_name has_photo history is_card_opened is_own message next_check_on professional_name reason \
        same_document_refused same_number state user_id version was_refused_or_suspended";
    assert_eq!(keys(data).join(" "), fields);
    assert_eq!(data["document"], json!({ "type": "cpf", "ending": "25" }));
    assert_eq!(data["check_again_on"], "2026-01-01");
    assert_eq!(data["next_check_on"].as_str().unwrap().len(), 10);
    let history = data["history"].as_array().unwrap();
    let line = "creci_number creci_state event message occurred_at reason source team_user_name";
    assert_eq!(keys(&history[0]).join(" "), line);
    let events: Vec<&str> = history
        .iter()
        .map(|line| line["event"].as_str().unwrap())
        .collect();
    assert_eq!(events, ["approved", "card_opened"]);
    assert_eq!(history[0]["team_user_name"], "Bruno Exemplo");

    let account = world.workspace_id.to_string();
    let session = bruno.user.session_id.to_string();
    let team = bruno.user.user_id.to_string();
    let hidden = [
        "marca",
        "52998224725",
        "example.com",
        "62910000001",
        "http",
        &account,
        &session,
        &team,
    ];
    for answer in [&list, &search, &case] {
        let text = String::from_utf8(answer.bytes.clone()).unwrap();
        for mark in hidden {
            assert!(!text.contains(mark), "{mark} in {text}");
        }
    }

    let close = "UPDATE auth.users SET deleted_at = now() WHERE id = $1";
    world.run(close, bruno.user.user_id).await;
    let line = bruno.case(ana).await["history"][0].clone();
    assert_eq!(line["event"], "approved");
    assert!(line["team_user_name"].is_null());
}

#[sqlx::test(migrations = "./migrations")]
async fn each_look_at_the_card_is_one_record_and_the_photo_leaves_clean(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12345").await;
    assert_eq!(bruno.case(ana).await["is_card_opened"], false);

    for _ in 0..2 {
        let card = bruno.open_card(ana).await;
        assert_eq!(card.status, 200);
        assert_eq!(card.bytes, b"clean:stored marca-card");
        for (name, value) in [
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_TYPE, "image/webp"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ] {
            assert_eq!(card.headers[name], value);
        }
        let headers = format!("{:?}", card.headers);
        assert!(!headers.contains("marca"), "{headers}");
        assert!(!headers.contains(&world.workspace_id.to_string()));
    }
    let look = (bruno.user.user_id, bruno.user.session_id);
    assert_eq!(world.looks(ana).await, [look, look]);
    assert_eq!(bruno.case(ana).await["is_card_opened"], true);
    // Of who asks, and not of anybody of the team.
    let caio = world.team(Uuid::now_v7());
    assert_eq!(caio.case(ana).await["is_card_opened"], false);

    let photo = format!("/{ana}/photo");
    let answer = bruno.get(&photo).await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.bytes, b"clean:stored marca-photo");
    assert_eq!(answer.headers[header::CACHE_CONTROL], "no-store");
    let without = "UPDATE auth.broker_profiles SET photo_key = NULL, photo_workspace_id = NULL WHERE user_id = $1";
    world.run(without, ana).await;
    assert_eq!(bruno.get(&photo).await.status, 404);
    assert_eq!(bruno.case(ana).await["has_photo"], false);
    assert_eq!(world.looks(ana).await.len(), 2);
}

struct UnreadablePhotos;

#[async_trait]
impl PhotoCleaner for UnreadablePhotos {
    async fn clean(&self, _: Vec<u8>, _: u32) -> Result<Vec<u8>, UseCaseError> {
        Err(UseCaseError::validation("card", "Esta foto não abre."))
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn without_the_record_there_is_no_photo_and_without_the_photo_the_record_stays(pool: PgPool) {
    let mut world = World::new(&pool).await;
    let bruno = world.bruno().await.user.user_id;
    let ana = world.asking(1, "12345").await;
    let refuse =
        "ALTER TABLE auth.creci_check_events ADD CONSTRAINT nothing CHECK (event = 'asked')";
    sqlx::query(refuse).execute(&pool).await.unwrap();
    let card = world.team(bruno).open_card(ana).await;
    assert_eq!(card.error(), (500, "internal_error".into()));
    assert!(world.looks(ana).await.is_empty());
    let accept = "ALTER TABLE auth.creci_check_events DROP CONSTRAINT nothing";
    sqlx::query(accept).execute(&pool).await.unwrap();

    let full = world.context.storage.clone();
    world.context.storage = Arc::new(InMemoryStorage::default());
    let card = world.team(bruno).open_card(ana).await;
    assert_eq!(card.status, 502);
    assert_eq!(world.looks(ana).await.len(), 1);

    world.context.storage = full;
    world.context.photo_cleaner = Some(Arc::new(UnreadablePhotos));
    let card = world.team(bruno).open_card(ana).await;
    assert_eq!(card.error(), (422, "card".into()));
    assert_eq!(world.looks(ana).await.len(), 2);

    // Neither of these looks proves anything.
    assert_eq!(world.shown(ana).await, 0);
    let team = world.team(bruno);
    let case = team.case(ana).await;
    assert_eq!(case["is_card_opened"], false);
    let answer = team.post(ana, "approval", approval(&case)).await;
    assert_eq!(answer.error(), (409, "refused".into()));

    // Nor is a photo that was ready answered without its record.
    world.context.photo_cleaner = Some(Arc::new(FakePhotoCleaner));
    let refuse =
        "ALTER TABLE auth.creci_check_events ADD CONSTRAINT nothing CHECK (event <> 'card_shown')";
    sqlx::query(refuse).execute(&pool).await.unwrap();
    let card = world.team(bruno).open_card(ana).await;
    assert_eq!(card.error(), (500, "internal_error".into()));

    // Never the bytes as they were stored.
    world.context.photo_cleaner = None;
    assert_eq!(world.team(bruno).open_card(ana).await.status, 500);
}

#[sqlx::test(migrations = "./migrations")]
async fn whatever_somebody_opens_of_a_person_leaves_its_record_before_the_answer(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12345").await;
    let bia = world.asking(2, "12345").await;
    let decided = "UPDATE auth.creci_checks SET asked_at = NULL, card_workspace_id = NULL, card_key = NULL, \
        decision = 'approved', source = 'council_search', decided_at = now(), decided_by_user_id = gen_random_uuid(), \
        check_again_on = '2030-01-01'";
    sqlx::query(decided).execute(&pool).await.unwrap();
    let found = "/search?state=GO&number=12345";
    let case = format!("/{ana}");
    let photo = format!("/{ana}/photo");

    // The list is the work itself, and who is not there is nobody.
    bruno.get("?list=due").await;
    bruno.get(&format!("/{}", Uuid::now_v7())).await;
    assert!(world.views().await.is_empty());

    for uri in [&case, &photo] {
        assert_eq!(bruno.get(uri).await.status, 200);
    }
    assert_eq!(people(&bruno.get(found).await).len(), 2);
    let nobody = bruno.get("/search?state=GO&number=9").await;
    assert!(people(&nobody).is_empty());
    let mut views = world.views().await;
    let (team, session) = (bruno.user.user_id, bruno.user.session_id);
    assert!(views.iter().all(|view| (view.0, view.1) == (team, session)));
    let last = views.split_off(2);
    let of = |what: &str, person| (team, session, what.to_string(), person);
    assert_eq!(views, [of("case", Some(ana)), of("photo", Some(ana))]);
    assert_eq!(last.len(), 3);
    for person in [Some(ana), Some(bia), None] {
        assert!(last.contains(&of("search", person)));
    }

    let refuse = "ALTER TABLE auth.creci_case_views ADD CONSTRAINT nothing CHECK (false) NOT VALID";
    sqlx::query(refuse).execute(&pool).await.unwrap();
    for uri in [case.as_str(), &photo, found, "/search?state=GO&number=9"] {
        let answer = bruno.get(uri).await;
        assert_eq!(answer.error(), (500, "internal_error".into()), "{uri}");
    }
}

/// Counts the files that were read and not cleaned yet.
struct CountedPhotos {
    files: Arc<dyn Storage>,
    in_memory: AtomicUsize,
    most: AtomicUsize,
}

#[async_trait]
impl Storage for CountedPhotos {
    async fn put(&self, _: Uuid, _: &str, _: Vec<u8>, _: &str) -> Result<(), UseCaseError> {
        unreachable!()
    }

    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        let now = self.in_memory.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        self.files.read(workspace_id, key).await
    }

    async fn presigned_get(
        &self,
        _: Uuid,
        _: &str,
        _: std::time::Duration,
    ) -> Result<String, UseCaseError> {
        unreachable!()
    }

    async fn delete(&self, _: Uuid, _: &str) -> Result<(), UseCaseError> {
        unreachable!()
    }

    async fn list(&self, _: Uuid, _: &str) -> Result<Vec<String>, UseCaseError> {
        unreachable!()
    }
}

#[async_trait]
impl PhotoCleaner for CountedPhotos {
    async fn clean(&self, photo: Vec<u8>, _: u32) -> Result<Vec<u8>, UseCaseError> {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        self.in_memory.fetch_sub(1, Ordering::SeqCst);
        Ok(photo)
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn no_photo_is_read_while_another_is_being_opened(pool: PgPool) {
    let mut world = World::new(&pool).await;
    let photos = Arc::new(CountedPhotos {
        files: world.context.storage.clone(),
        in_memory: AtomicUsize::new(0),
        most: AtomicUsize::new(0),
    });
    world.context.storage = photos.clone();
    world.context.photo_cleaner = Some(photos.clone());
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12345").await;
    let photo = format!("/{ana}/photo");
    let answers = tokio::join!(
        bruno.open_card(ana),
        bruno.get(&photo),
        bruno.open_card(ana),
        bruno.get(&photo),
    );
    let answers = [answers.0, answers.1, answers.2, answers.3];
    assert_eq!(answers.map(|answer| answer.status), [200; 4]);
    assert_eq!(photos.most.load(Ordering::SeqCst), 1);
}

/// Holds each photo until the test lets it go.
#[derive(Default)]
struct SlowPhotos {
    opening: Notify,
    go_on: Notify,
}

#[async_trait]
impl PhotoCleaner for SlowPhotos {
    async fn clean(&self, photo: Vec<u8>, _: u32) -> Result<Vec<u8>, UseCaseError> {
        self.opening.notify_one();
        self.go_on.notified().await;
        Ok(photo)
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_photo_that_took_long_proves_no_later_request_nor_reaches_a_closed_account(pool: PgPool) {
    let mut world = World::new(&pool).await;
    let bruno = world.bruno().await.user.user_id;
    let ana = world.asking(1, "12345").await;
    let photos = Arc::new(SlowPhotos::default());
    world.context.photo_cleaner = Some(photos.clone());
    let bruno = world.team(bruno);
    let open = || {
        let bruno = bruno.clone();
        tokio::spawn(async move { bruno.open_card(ana).await.status })
    };

    let card = open();
    photos.opening.notified().await;
    world.ask(ana, 0).await;
    photos.go_on.notify_one();
    assert_eq!(card.await.unwrap(), 200);
    let case = bruno.case(ana).await;
    assert_eq!(case["is_card_opened"], false);
    let answer = bruno.post(ana, "approval", approval(&case)).await;
    assert_eq!(answer.error(), (409, "refused".into()));

    let card = open();
    photos.opening.notified().await;
    let close = "UPDATE auth.users SET deleted_at = now() WHERE id = $1";
    world.run(close, ana).await;
    photos.go_on.notify_one();
    assert_eq!(card.await.unwrap(), 404);
    assert_eq!(world.shown(ana).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn nobody_approves_without_having_opened_that_card_after_that_request(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let caio = world.team(Uuid::now_v7());
    let ana = world.asking(1, "12345").await;
    let refused = (409, "refused".to_string());

    let body = approval(&bruno.case(ana).await);
    let answer = bruno.post(ana, "approval", body.clone()).await;
    assert_eq!(answer.error(), refused);
    assert_eq!(caio.open_card(ana).await.status, 200);
    let answer = bruno.post(ana, "approval", body).await;
    assert_eq!(answer.error(), refused);

    // Opened, and then asked again.
    assert_eq!(bruno.open_card(ana).await.status, 200);
    world.ask(ana, -1).await;
    let body = approval(&bruno.case(ana).await);
    let answer = bruno.post(ana, "approval", body).await;
    assert_eq!(answer.error(), refused);
    assert!(world.decisions(ana).await.is_empty());

    world.ask(ana, 1).await;
    let case = bruno.case(ana).await;
    for (field, wrong) in [
        ("confirms_registration", json!(false)),
        ("confirms_name", json!(false)),
        ("confirms_active", json!(false)),
        ("confirms_card", json!(false)),
        ("source", json!("a friend")),
    ] {
        let mut body = approval(&case);
        body[field] = wrong;
        let answer = bruno.post(ana, "approval", body).await;
        assert_eq!(answer.error(), (422, field.into()));
    }
    let answer = bruno.post(ana, "approval", approval(&case)).await;
    assert_eq!(answer.status, 204);
    assert_eq!(world.decisions(ana).await, ["approved"]);
    assert_eq!(world.notices(ana).await, 1);

    // The answer was lost, and it is sent again.
    let answer = bruno.post(ana, "approval", approval(&case)).await;
    assert_eq!(answer.error(), (409, "conflict".into()));
    assert_eq!(world.decisions(ana).await, ["approved"]);
    // Checking again has no card, and wants no look.
    let mut again = approval(&bruno.case(ana).await);
    again["confirms_card"] = json!(false);
    let answer = caio.post(ana, "approval", again).await;
    assert_eq!(answer.status, 204);
    let card = caio.open_card(ana).await;
    assert_eq!(card.error(), (409, "conflict".into()));
    assert_eq!(world.decisions(ana).await, ["approved", "approved"]);
    assert_eq!(world.notices(ana).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn who_approves_saw_whether_the_number_is_repeated(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12.345-f").await;
    let bia = world.asking(2, "012345F").await;
    let elsewhere = world.broker(3, "12345F").await;
    let state = "UPDATE auth.broker_profiles SET creci_state = 'SP' WHERE user_id = $1";
    world.run(state, elsewhere).await;
    world.ask(elsewhere, 5).await;
    bruno.check(elsewhere).await;
    let mut bodies = Vec::new();
    for person in [ana, bia] {
        assert_eq!(bruno.open_card(person).await.status, 200);
        let case = bruno.case(person).await;
        assert_eq!(case["same_number"], false);
        bodies.push((person, approval(&case)));
    }

    // Both at the same moment: without the lock of the number, neither would see the other.
    let hold = "SELECT pg_advisory_xact_lock(hashtextextended('auth.creci_checks:GO:12345F', 0))";
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(hold).execute(&mut *tx).await.unwrap();
    let mut requests = Vec::new();
    for (person, body) in bodies {
        let bruno = bruno.clone();
        let request = async move { (bruno.post(person, "approval", body).await.status, person) };
        requests.push(tokio::spawn(request));
    }
    wait_for_a_blocked_query(&pool).await;
    tx.commit().await.unwrap();
    let mut answers = Vec::new();
    for request in requests {
        answers.push(request.await.unwrap());
    }
    answers.sort_unstable();
    assert_eq!([answers[0].0, answers[1].0], [204, 409]);

    let left = answers[1].1;
    let case = bruno.case(left).await;
    assert_eq!(case["same_number"], true);
    let answer = bruno.post(left, "approval", approval(&case)).await;
    assert_eq!(answer.status, 204);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_numbers_of_only_zeros_are_not_the_same_number(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let checked = world.asking(1, "000").await;
    let suspended = world.asking(2, "00").await;
    for person in [checked, suspended] {
        bruno.check(person).await;
    }
    assert_eq!(bruno.suspend(suspended).await.status, 204);
    let ana = world.asking(3, "0").await;
    assert_eq!(bruno.case(ana).await["same_number"], false);
}

#[sqlx::test(migrations = "./migrations")]
async fn who_was_suspended_is_noticed_in_another_login_also_while_waiting(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12345").await;
    bruno.check(ana).await;
    assert_eq!(bruno.suspend(ana).await.status, 204);
    let same_document = world.asking(2, "999").await;
    let another = "UPDATE auth.broker_profiles SET document = '11144477735' WHERE user_id = $1";
    let mut others = Vec::new();
    for (place, number) in [(3, "012.345"), (4, "777"), (5, "888")] {
        let person = world.broker(place, number).await;
        world.run(another, person).await;
        world.ask(person, 5).await;
        others.push(person);
    }
    let [same_number, new_number, stranger] = others[..] else {
        panic!("three people")
    };
    let signs = async |person: Uuid| {
        let case = bruno.case(person).await;
        let sign = |name: &str| case[name].as_bool().unwrap();
        [
            sign("same_number"),
            sign("same_document_refused"),
            sign("was_refused_or_suspended"),
        ]
    };

    // Suspended, then waiting, and then waiting with another number.
    let change = "UPDATE auth.broker_profiles SET creci_number = '777' WHERE user_id = $1";
    for step in 0..3 {
        if step == 2 {
            world.run(change, ana).await;
        }
        if step > 0 {
            world.ask(ana, 0).await;
        }
        assert_eq!(signs(same_number).await, [true, false, false], "{step}");
        assert_eq!(signs(same_document).await, [false, true, false], "{step}");
        let repeated = step == 2;
        assert_eq!(signs(new_number).await, [repeated, false, false], "{step}");
        assert_eq!(signs(stranger).await, [false; 3], "{step}");
    }

    // A photo that nobody could read says nothing of the other logins with that document, and a real refusal does.
    for (reason, is_noticed) in [("card_unreadable", false), ("not_found", true)] {
        let mut body = refusal(&bruno.case(stranger).await);
        body["reason"] = json!(reason);
        assert_eq!(bruno.post(stranger, "refusal", body).await.status, 204);
        let [_, by_document, by_login] = signs(new_number).await;
        assert_eq!((by_document, by_login), (is_noticed, false), "{reason}");
        let [_, by_document, by_login] = signs(stranger).await;
        assert_eq!((by_document, by_login), (false, true), "{reason}");
        world.ask(stranger, 0).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_impostor_refused_with_the_document_of_somebody_does_not_accuse_the_owner(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12345").await;
    let impostor = world.asking(2, "999").await;
    let body = refusal(&bruno.case(impostor).await);
    assert_eq!(bruno.post(impostor, "refusal", body).await.status, 204);

    for (person, by_login, by_document) in [(ana, false, true), (impostor, true, false)] {
        let case = bruno.case(person).await;
        assert_eq!(case["was_refused_or_suspended"], by_login);
        assert_eq!(case["same_document_refused"], by_document);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn nobody_decides_nor_opens_the_card_of_their_own_creci(pool: PgPool) {
    let world = World::new(&pool).await;
    let ana = world.asking(1, "12345").await;
    // Other logins of hers, known by the document of the profile and of the individual account.
    let by_profile = insert_user(&pool, "outra@example.com", "62988880002").await;
    let profile = "INSERT INTO auth.broker_profiles (user_id, document_type, document, created_at, updated_at) \
        VALUES ($1, 'cpf', '52998224725', now(), now())";
    world.run(profile, by_profile).await;
    let by_account = insert_user(&pool, "mais.uma@example.com", "62988880003").await;
    let owner = "INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at) \
        SELECT gen_random_uuid(), id, $1, 'owner', now(), now() FROM auth.workspaces";
    world.run(owner, by_account).await;
    let refused = (409, "refused".to_string());
    for own in [ana, by_profile, by_account] {
        let own = world.team(own);
        let case = own.case(ana).await;
        assert_eq!(case["is_own"], true);
        let list = own.get("?list=waiting").await.json();
        assert_eq!(list["data"][0]["is_own"], true);

        assert_eq!(own.open_card(ana).await.error(), refused);
        let answer = own.post(ana, "approval", approval(&case)).await;
        assert_eq!(answer.error(), refused);
        let answer = own.post(ana, "refusal", refusal(&case)).await;
        assert_eq!(answer.error(), refused);
        assert_eq!(own.suspend(ana).await.error(), refused);
    }
    assert!(world.decisions(ana).await.is_empty());
    assert!(world.looks(ana).await.is_empty());

    // Of the team, and with another document.
    let bruno = world.bruno().await;
    let another = "INSERT INTO auth.broker_profiles (user_id, document_type, document, created_at, updated_at) \
        VALUES ($1, 'cpf', '11144477735', now(), now())";
    world.run(another, bruno.user.user_id).await;
    assert_eq!(bruno.case(ana).await["is_own"], false);
    bruno.check(ana).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn data_changed_after_the_case_was_read_decides_nothing(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let changes = [
        "UPDATE auth.broker_profiles SET full_name = 'Outra Pessoa' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET professional_name = 'Outra' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET document = '11144477735' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET document_type = 'cnpj' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET creci_number = '12346' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET creci_state = 'SP' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET creci_type = 'company' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET professional_name = NULL WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET identification_version = 0 WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET creci_card_key = 'another' WHERE user_id = $1",
        "UPDATE auth.broker_profiles SET creci_card_key = NULL, creci_card_workspace_id = NULL WHERE user_id = $1",
        "DELETE FROM auth.broker_profiles WHERE user_id = $1",
    ];
    let conflict = (409, "conflict".to_string());
    for (place, change) in changes.into_iter().enumerate() {
        let person = world.asking(place, &format!("{place}00")).await;
        let list = bruno.get("?list=waiting").await;
        assert_eq!(people(&list), [person], "{change}");
        assert_eq!(bruno.open_card(person).await.status, 200);
        let case = bruno.case(person).await;
        world.run(change, person).await;

        let answer = bruno.post(person, "approval", approval(&case)).await;
        assert_eq!(answer.error(), conflict, "{change}");
        let answer = bruno.post(person, "refusal", refusal(&case)).await;
        assert_eq!(answer.error(), conflict, "{change}");
        let card = bruno.open_card(person).await;
        assert_eq!(card.error(), conflict, "{change}");
        // The list, in SQL, and the case, by the rule, say the same.
        assert_eq!(bruno.case(person).await["state"], "request_changed");
        let list = bruno.get("?list=waiting").await;
        assert!(people(&list).is_empty(), "{change}");
        assert_eq!(list.json()["counts"]["waiting"], 0);
        assert!(world.decisions(person).await.is_empty());
        assert_eq!(world.looks(person).await.len(), 1);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn of_two_decisions_at_once_only_one_is_taken(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let caio = world.team(Uuid::now_v7());
    let ana = world.asking(1, "12345").await;
    assert_eq!(bruno.open_card(ana).await.status, 200);
    let case = bruno.case(ana).await;

    let mut tx = pool.begin().await.unwrap();
    let hold = "SELECT 1 FROM auth.broker_profiles WHERE user_id = $1 FOR UPDATE";
    sqlx::query(hold).bind(ana).execute(&mut *tx).await.unwrap();
    let mut requests = Vec::new();
    for (who, action, body) in [
        (bruno, "approval", approval(&case)),
        (caio, "refusal", refusal(&case)),
    ] {
        let request = async move { who.post(ana, action, body).await.status };
        requests.push(tokio::spawn(request));
    }
    wait_for_a_blocked_query(&pool).await;
    tx.commit().await.unwrap();
    let mut answers = Vec::new();
    for request in requests {
        answers.push(request.await.unwrap());
    }
    answers.sort_unstable();

    assert_eq!(answers, [204, 409]);
    assert_eq!(world.decisions(ana).await.len(), 1);
    assert_eq!(world.notices(ana).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_suspension_always_counts_and_repeated_is_the_same(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12345").await;
    let answer = bruno.suspend(ana).await;
    assert_eq!(answer.error(), (409, "refused".into()));
    assert_eq!(bruno.case(ana).await["can_be_suspended"], false);
    bruno.check(ana).await;

    // Changes a letter and asks again, to run from it.
    let change = "UPDATE auth.broker_profiles SET creci_number = '12346' WHERE user_id = $1";
    world.run(change, ana).await;
    let case = bruno.case(ana).await;
    assert_eq!(case["state"], "data_changed");
    assert_eq!(case["can_be_suspended"], true);
    world.ask(ana, 0).await;
    assert_eq!(bruno.case(ana).await["can_be_suspended"], true);
    for (reason, message, field) in [
        ("card_unreadable", Value::Null, "reason"),
        ("invented", Value::Null, "reason"),
        ("other", json!("curto"), "message"),
        ("reported", json!("um texto que ninguém pediu"), "message"),
    ] {
        let body = json!({ "reason": reason, "message": message });
        let answer = bruno.post(ana, "suspension", body).await;
        assert_eq!(answer.error(), (422, field.into()), "{reason}");
    }
    for _ in 0..3 {
        assert_eq!(bruno.suspend(ana).await.status, 204);
    }
    assert_eq!(world.decisions(ana).await, ["approved", "suspended"]);
    assert_eq!(world.notices(ana).await, 2);
    assert!(people(&bruno.get("?list=waiting").await).is_empty());
    let case = bruno.case(ana).await;
    assert_eq!(case["state"], "suspended");
    assert_eq!(case["reason"], "reported");
    assert_eq!(case["can_be_suspended"], false);
    assert_eq!(case["was_refused_or_suspended"], true);

    // Only an approval of a new request brings the person back.
    world.ask(ana, 1).await;
    bruno.check(ana).await;
    let barred = "SELECT barred_at IS NOT NULL FROM auth.creci_checks WHERE user_id = $1";
    let barred = sqlx::query_scalar(barred).bind(ana).fetch_one(&pool);
    let barred: bool = barred.await.unwrap();
    assert!(!barred);
}

/// Criterion 29 of `docs/product/catalogue.md`: the number that ends the addresses released to the account and by it.
#[sqlx::test(migrations = "./migrations")]
async fn only_a_decision_that_bars_raises_the_number_of_the_account(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12345").await;
    insert_member(&pool, world.workspace_id, ana, Role::Owner).await;
    let other = insert_workspace(&pool, "11144477735").await;
    insert_member(&pool, other, bruno.user.user_id, Role::Owner).await;
    let assert_epoch = async |expected: i64, after: &str| {
        let asked = [world.workspace_id, other];
        let epochs = world.context.access_epochs(&asked).await.unwrap();
        let expected = [(world.workspace_id, expected), (other, 0)];
        assert_eq!(epochs, expected.into(), "{after}");
    };
    let refuse = async |reason: &str| {
        let body = json!({ "version": bruno.case(ana).await["version"], "reason": reason });
        assert_eq!(bruno.post(ana, "refusal", body).await.status, 204);
    };

    refuse("card_unreadable").await;
    assert_epoch(0, "a bad photo").await;
    world.ask(ana, 4).await;
    bruno.check(ana).await;
    assert_epoch(0, "approved").await;
    for _ in 0..2 {
        assert_eq!(bruno.suspend(ana).await.status, 204);
        assert_epoch(1, "suspended").await;
    }
    world.ask(ana, 3).await;
    refuse("card_unreadable").await;
    assert_epoch(1, "a bad photo of who was barred").await;
    world.ask(ana, 2).await;
    refuse("not_found").await;
    assert_epoch(2, "refused").await;
    world.ask(ana, 1).await;
    bruno.check(ana).await;
    assert_epoch(2, "approved again").await;
}

/// The two steps of `docs/ops/erase-account.sql`, while a decision waits for them.
#[sqlx::test(migrations = "./migrations")]
async fn an_account_closed_or_erased_in_the_middle_is_nobody(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let hold = "SELECT 1 FROM auth.users WHERE id = $1 FOR UPDATE";
    let close = vec!["UPDATE auth.users SET deleted_at = now() WHERE id = $1"];
    let erase = vec![
        "DELETE FROM auth.creci_case_views WHERE user_id = $1",
        "DELETE FROM auth.creci_check_events WHERE user_id = $1",
        "DELETE FROM auth.creci_checks WHERE user_id = $1",
        "DELETE FROM auth.broker_profiles WHERE user_id = $1",
    ];
    for (place, steps) in [close, erase].into_iter().enumerate() {
        let person = world.asking(place, "12345").await;
        assert_eq!(bruno.open_card(person).await.status, 200);
        let case = bruno.case(person).await;

        let mut tx = pool.begin().await.unwrap();
        for step in std::iter::once(hold).chain(steps) {
            let step = sqlx::query(step).bind(person).execute(&mut *tx);
            step.await.unwrap();
        }
        let deciding = tokio::spawn({
            let bruno = bruno.clone();
            let body = approval(&case);
            async move { bruno.post(person, "approval", body).await.status }
        });
        wait_for_a_blocked_query(&pool).await;
        tx.commit().await.unwrap();

        assert_eq!(deciding.await.unwrap(), 404);
        assert!(world.decisions(person).await.is_empty());
        assert_eq!(world.notices(person).await, 0);
        for uri in [format!("/{person}"), format!("/{person}/photo")] {
            assert_eq!(bruno.get(&uri).await.status, 404);
        }
        assert_eq!(bruno.open_card(person).await.status, 404);
        assert_eq!(bruno.suspend(person).await.status, 404);
        let answer = bruno.post(person, "refusal", refusal(&case)).await;
        assert_eq!(answer.status, 404);
        let list = bruno.get("?list=waiting").await;
        assert!(people(&list).is_empty());
        assert_eq!(list.json()["counts"]["waiting"], 0);
    }
    let never_asked = world.broker(9, "12345").await;
    for uri in [
        format!("/{never_asked}"),
        format!("/{never_asked}/photo"),
        "/not-an-id".into(),
    ] {
        assert_eq!(bruno.get(&uri).await.status, 404);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_queue_goes_from_the_oldest_and_each_row_is_in_one_page(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let moment = "UPDATE auth.creci_checks SET asked_at = '2026-12-01'::timestamptz - $2 * interval '1 minute' \
                  WHERE user_id = $1";
    let mut asked = Vec::new();
    for place in 0..45_usize {
        let person = world.asking(place, &(1000 + place).to_string()).await;
        // Three by three at the same moment.
        let minutes = i32::try_from(place / 3).unwrap();
        let update = sqlx::query(moment).bind(person).bind(minutes);
        update.execute(&pool).await.unwrap();
        asked.push((-minutes, person));
    }
    asked.sort_unstable();
    let expected: Vec<Uuid> = asked.into_iter().map(|(_, person)| person).collect();

    let mut read = Vec::new();
    for (page, length) in [(1, 20), (2, 20), (3, 5), (4, 0)] {
        let answer = bruno.get(&format!("?list=waiting&page={page}")).await;
        let body = answer.json();
        assert_eq!(body["counts"], json!({ "waiting": 45, "due": 0 }));
        let meta = json!({ "page": page, "per_page": 20, "total": 45 });
        assert_eq!(body["meta"], meta);
        let of_the_page = people(&answer);
        assert_eq!(of_the_page.len(), length);
        read.extend(of_the_page);
    }
    assert_eq!(read, expected);

    // Only whose day came, also when it is today in Brazil, and whose data are the same.
    let approve = "UPDATE auth.creci_checks SET asked_at = NULL, card_workspace_id = NULL, card_key = NULL, \
        decision = 'approved', source = 'council_search', decided_at = now(), decided_by_user_id = gen_random_uuid(), \
        check_again_on = (now() AT TIME ZONE 'America/Sao_Paulo')::date + $2 WHERE user_id = $1";
    for (person, days) in expected.iter().zip([0, -9, 1, -3]) {
        let update = sqlx::query(approve).bind(person).bind(days);
        update.execute(&pool).await.unwrap();
    }
    let change = "UPDATE auth.broker_profiles SET creci_number = '1' WHERE user_id = $1";
    world.run(change, expected[3]).await;
    let due = bruno.get("?list=due").await;
    assert_eq!(people(&due), [expected[1], expected[0]]);
    let body = due.json();
    assert_eq!(body["counts"], json!({ "waiting": 41, "due": 2 }));
    assert_eq!(body["meta"]["total"], 2);
    assert_eq!(body["data"][0]["state"], "checked");

    for query in ["?list=all", "", "?list=due&page=0"] {
        assert_eq!(bruno.get(query).await.status, 422, "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_search_finds_who_was_decided_by_the_whole_number_also_an_old_one(pool: PgPool) {
    let world = World::new(&pool).await;
    let bruno = world.bruno().await;
    let ana = world.asking(1, "12.345-F").await;
    let search = async |number: &str| {
        let uri = format!("/search?state=go&number={number}");
        people(&bruno.get(&uri).await)
    };
    assert!(search("12345F").await.is_empty(), "not decided yet");
    bruno.check(ana).await;
    for number in ["12345f", "0012.345-F"] {
        assert_eq!(search(number).await, [ana], "{number}");
    }
    for number in ["12345", "2345F"] {
        assert!(search(number).await.is_empty(), "{number}");
    }

    let change = "UPDATE auth.broker_profiles SET creci_number = '777' WHERE user_id = $1";
    world.run(change, ana).await;
    world.ask(ana, 0).await;
    assert_eq!(search("12345F").await, [ana]);
    assert_eq!(search("777").await, [ana]);
    let elsewhere = bruno.get("/search?state=SP&number=777").await;
    assert!(people(&elsewhere).is_empty());
    for (query, field) in [
        ("state=XX&number=777", "state"),
        ("state=&number=777", "state"),
        ("state=GO&number=", "number"),
        ("state=GO&number=Ana", "number"),
        ("state=GO&number=0.00-0", "number"),
    ] {
        let answer = bruno.get(&format!("/search?{query}")).await;
        assert_eq!(answer.error(), (422, field.into()), "{query}");
    }
    let close = "UPDATE auth.users SET deleted_at = now() WHERE id = $1";
    world.run(close, ana).await;
    assert!(search("777").await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn each_person_of_the_team_has_a_limit_of_each_thing_in_an_hour(pool: PgPool) {
    let mut world = World::new(&pool).await;
    let one = |scope| RateLimit::rolling(scope, 1, Duration::HOUR);
    let limits = &mut world.context.config.limits;
    limits.creci_cases_per_team_user = one("creci_cases_per_team_user");
    limits.creci_searches_per_team_user = one("creci_searches_per_team_user");
    limits.cards_opened_per_team_user = one("cards_opened_per_team_user");
    limits.creci_photos_per_team_user = one("creci_photos_per_team_user");
    limits.creci_decisions_per_team_user = one("creci_decisions_per_team_user");
    let ana = world.asking(1, "12345").await;
    let bruno = world.bruno().await;
    let caio = world.team(Uuid::now_v7());

    let never_approved = json!({ "reason": "reported" });
    for (method, path, body, first) in [
        ("GET", ana.to_string(), Value::Null, 200),
        ("GET", "search?state=GO&number=1".into(), Value::Null, 200),
        ("GET", format!("{ana}/photo"), Value::Null, 200),
        ("POST", format!("{ana}/card-views"), Value::Null, 200),
        ("POST", format!("{ana}/suspension"), never_approved, 409),
    ] {
        for (who, status) in [(&bruno, first), (&bruno, 429), (&caio, first)] {
            let uri = format!("/creci-checks/{path}");
            let answer = who.send(method, uri, body.clone()).await;
            assert_eq!(answer.status, status, "{method} {path}");
            let says_when = answer.headers.contains_key(header::RETRY_AFTER);
            assert_eq!(says_when, status == 429);
        }
    }
    // The refused one left no record.
    assert_eq!(world.looks(ana).await.len(), 2);
}
