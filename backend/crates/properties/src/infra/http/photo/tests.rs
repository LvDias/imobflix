use std::collections::BTreeSet;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use axum::Extension;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use shared_kernel::{Encryption, InMemoryStorage, OutboxEvent, Storage, clock};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::{NoContext, Timestamp};

use super::*;
use crate::PropertiesContext;
use crate::application::ports::fakes::{
    InMemoryFollowedDeals, InMemoryMemberDirectory, InMemoryOwnerDirectory, InMemoryRevealLimit,
};
use crate::application::ports::{
    Member, PhotoLimits, PhotoPreparer, PhotoSpace, PreparedVersion, SpaceAlert, SpaceWarning,
    UnreadablePhoto,
};
use crate::application::repositories::traits::{
    LogoProgress, PhotoAlbum, PhotoLogoChange, PhotoLogoVersions, PhotoOrder, PhotoRepository,
    Recorded, Registered, TakenPhoto,
};
use crate::application::scope::{SeenBy, Writer};
use crate::application::usecases::photo::clean_up::CleanUpPhotosUseCase;
use crate::application::usecases::photo::prepare::PreparePhotoUseCase;
use crate::application::usecases::photo::watch_space::WatchPhotoSpaceUseCase;
use crate::application::usecases::property::PropertyDesk;
use crate::application::usecases::property::{MANAGE, READ};
use crate::enterprise::entities::{Photo, PhotoLogo};
use crate::infra::database::{PostgresPhotoRepository, PostgresPropertyRepository};
use crate::infra::images::WebpPreparer;
use crate::infra::images::tests::{
    CAMERA, LATITUDE, holds, jpg, jpg_that_says, png_that_says, with_place,
};
use crate::test_support::{
    CustomersOf, DealsOfUnits, SteadyMembers, actor, ample_space, migrated, photo_space,
};

mod developments;
mod logo;

pub(crate) struct Api {
    pub pool: PgPool,
    pub router: Router,
    pub context: PropertiesContext,
    pub members: Arc<InMemoryMemberDirectory>,
    pub storage: Arc<InMemoryStorage>,
    pub owners: Arc<InMemoryOwnerDirectory>,
    pub ana: Actor,
    pub property: String,
}

fn id_of(value: &Value) -> String {
    value["id"].as_str().unwrap().to_string()
}

impl Api {
    pub async fn new(pool: &PgPool) -> Self {
        Self::with_space(pool, ample_space()).await
    }

    async fn with_space(pool: &PgPool, space: PhotoSpace) -> Self {
        migrated(pool).await;
        let members = Arc::new(InMemoryMemberDirectory::default());
        let storage = Arc::new(InMemoryStorage::default());
        let owners = Arc::new(InMemoryOwnerDirectory::default());
        let context = PropertiesContext {
            pool: pool.clone(),
            members: members.clone(),
            owners: owners.clone(),
            followed_deals: Arc::new(InMemoryFollowedDeals::default()),
            owner_lock: Arc::new(CustomersOf(owners.clone())),
            member_lock: Arc::new(SteadyMembers),
            reserved_deals: Arc::new(DealsOfUnits::default()),
            reveal_limit: Arc::new(InMemoryRevealLimit::default()),
            encryption: Encryption::from_hex(&"02".repeat(32)).unwrap(),
            storage: storage.clone(),
            photo_space: space.clone(),
            agency_properties_enabled: false,
            referrals_enabled: true,
            owner_search_enabled: true,
            rental_fees_enabled: false,
            transfer_shares_enabled: false,
            is_delivery_paused: false,
        };
        let mut api = Self {
            pool: pool.clone(),
            router: crate::router(&context)
                .merge(crate::developments_router(&context))
                .merge(crate::rental_months_router(&context))
                .merge(crate::ad_texts_router(&context)),
            context,
            members,
            storage,
            owners,
            ana: actor(Uuid::now_v7(), &[]),
            property: String::new(),
        };
        api.ana = api.person(Uuid::now_v7(), &[READ, WRITE, MANAGE]);
        api.property = api.new_property(&api.ana).await;
        api
    }

    pub fn person(&self, workspace_id: Uuid, permissions: &[&str]) -> Actor {
        let actor = actor(workspace_id, permissions);
        let member = Member {
            id: Uuid::now_v7(),
            user_id: actor.user_id(),
            name: "Pessoa Inventada".into(),
        };
        self.members.add(workspace_id, member);
        actor
    }

    pub async fn new_property(&self, who: &Actor) -> String {
        let body = json!({ "action_id": Uuid::now_v7(), "purpose": "sale", "category": "lot",
            "state": "GO", "city": "Goiânia", "district": "Setor Bueno" });
        let (status, created) = self.json(who, "POST", "/properties", body).await;
        assert_eq!(status, 201);
        format!("/properties/{}", id_of(&created["data"]))
    }

    pub async fn call(&self, who: &Actor, method: &str, uri: &str, body: Vec<u8>) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        let router = self.router.clone().layer(Extension(who.clone()));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    pub async fn json(&self, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
        self.call(who, method, uri, body.to_string().into()).await
    }

    fn photos(&self) -> String {
        format!("{}/photos", self.property)
    }

    async fn send_as(
        &self,
        who: &Actor,
        (action_id, batch_id, place): (Uuid, Uuid, i16),
        bytes: Vec<u8>,
    ) -> (u16, Value) {
        let photos = self.photos();
        let uri = format!("{photos}?action_id={action_id}&batch_id={batch_id}&place={place}");
        self.call(who, "POST", &uri, bytes).await
    }

    async fn send(&self, bytes: Vec<u8>) -> (u16, Value) {
        let keys = (Uuid::now_v7(), Uuid::now_v7(), 1);
        self.send_as(&self.ana, keys, bytes).await
    }

    async fn sent(&self, bytes: Vec<u8>) -> String {
        let (status, sent) = self.send(bytes).await;
        assert_eq!(status, 201, "{sent}");
        id_of(&sent["data"])
    }

    async fn album(&self) -> Value {
        let (status, album) = self.call(&self.ana, "GET", &self.photos(), vec![]).await;
        assert_eq!(status, 200, "{album}");
        album
    }

    async fn order(&self) -> Vec<String> {
        let album = self.album().await;
        album["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(id_of)
            .collect()
    }

    async fn prepare_with(&self, preparer: impl PhotoPreparer + 'static) -> bool {
        let photos = Arc::new(PostgresPhotoRepository::new(
            self.pool.clone(),
            ample_space(),
        ));
        PreparePhotoUseCase::new(photos, self.storage.clone(), Arc::new(preparer))
            .handle()
            .await
            .unwrap()
    }

    async fn prepare_all(&self) {
        while self.prepare_with(WebpPreparer).await {}
    }

    async fn files(&self) -> BTreeSet<String> {
        let listed = self
            .storage
            .list(self.ana.workspace_id(), "property-photos");
        listed.await.unwrap().into_iter().collect()
    }

    pub async fn run(&self, sql: &'static str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    pub async fn set_removed(&self, is_removed: bool) {
        let (status, property) = self.call(&self.ana, "GET", &self.property, vec![]).await;
        let (method, uri) = match is_removed {
            true => {
                assert_eq!(status, 200);
                let version = &property["data"]["version"];
                ("DELETE", format!("{}?version={version}", self.property))
            }
            false => ("POST", format!("{}/restoration", self.property)),
        };
        let (status, answer) = self.call(&self.ana, method, &uri, vec![]).await;
        assert!((200..300).contains(&status), "{answer}");
    }
}

struct Breaking;

impl PhotoPreparer for Breaking {
    fn prepare(
        &self,
        _: Vec<u8>,
        _: PhotoKind,
        _: Option<Vec<u8>>,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
        panic!("a decoder that breaks");
    }
}

/// Does what happens to a photo while it is being prepared.
struct Meanwhile(PgPool, &'static str);

impl PhotoPreparer for Meanwhile {
    fn prepare(
        &self,
        original: Vec<u8>,
        kind: PhotoKind,
        logo: Option<Vec<u8>>,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
        let (pool, sql) = (self.0.clone(), self.1);
        let done = tokio::runtime::Handle::current()
            .block_on(async move { sqlx::raw_sql(sql).execute(&pool).await });
        done.unwrap();
        WebpPreparer.prepare(original, kind, logo)
    }
}

#[sqlx::test(migrations = false)]
async fn a_photo_is_prepared_and_served_without_its_place_and_never_its_original(pool: PgPool) {
    let api = Api::new(&pool).await;
    let original = with_place(&jpg(700, 400), 1);
    let (status, sent) = api.send(original.clone()).await;
    assert_eq!(status, 201, "{sent}");
    let data = &sent["data"];
    assert_eq!(
        (&data["status"], &data["is_cover"], &data["versions"]),
        (&json!("preparing"), &json!(false), &json!([]))
    );
    assert_eq!(api.files().await.len(), 1);

    api.prepare_all().await;

    let album = api.album().await;
    let shown = &album["data"][0];
    assert_eq!(
        (&shown["status"], &shown["is_cover"]),
        (&json!("ready"), &json!(true))
    );
    let versions = shown["versions"].as_array().unwrap();
    let sizes: Vec<_> = versions
        .iter()
        .map(|version| [&version["width"], &version["height"]])
        .collect();
    assert_eq!(json!(sizes), json!([[320, 183], [640, 366], [700, 400]]));
    let workspace_id = api.ana.workspace_id();
    for version in versions {
        let url = version["url"].as_str().unwrap();
        assert!(url.ends_with("?expires_in=600"), "{url}");
        let key = url
            .strip_prefix(&format!("memory://{workspace_id}/"))
            .unwrap();
        let key = key.split('?').next().unwrap();
        let property_id = api.property.split('/').next_back().unwrap();
        assert!(!key.contains(property_id) && !key.contains(&id_of(shown)));
        let served = api.storage.get(workspace_id, key).unwrap();
        assert!(!holds(&served, CAMERA) && !holds(&served, &LATITUDE));
        let kind = api.storage.content_type(workspace_id, key);
        assert_eq!(kind.as_deref(), Some("image/webp"));
    }
    let files = api.files().await;
    assert_eq!(files.len(), 4);
    let kept = files.iter().find(|key| key.ends_with("/original")).unwrap();
    assert_eq!(api.storage.get(workspace_id, kept), Some(original));
    for answer in [&sent, &album] {
        assert!(!answer.to_string().contains("original"));
    }

    api.run("UPDATE properties.photos SET status = 'preparing', version_widths = '{}', version_heights = '{}', next_attempt_at = now()")
        .await;
    api.prepare_all().await;
    assert_eq!(api.files().await, files);
    assert_eq!(api.album().await["data"][0]["versions"], json!(versions));
}

#[sqlx::test(migrations = false)]
async fn repeating_the_key_gives_one_photo_only_to_the_same_person_and_property(pool: PgPool) {
    let api = Api::new(&pool).await;
    let bia = api.person(api.ana.workspace_id(), &[READ, WRITE]);
    let keys = (Uuid::now_v7(), Uuid::now_v7(), 1);
    let first = api.send_as(&api.ana, keys, jpg(10, 10)).await;
    let again = api.send_as(&api.ana, keys, jpg(10, 10)).await;
    assert_eq!((first.0, again.0), (201, 201));
    assert_eq!(id_of(&first.1["data"]), id_of(&again.1["data"]));
    assert_eq!(api.files().await.len(), 1);

    let (status, same) = api.send_as(&bia, keys, jpg(10, 10)).await;
    assert_eq!((status, &same["error"]["code"]), (409, &json!("refused")));
    assert_eq!(api.send_as(&bia, keys, jpg(12, 10)).await.0, 201);
    assert_eq!(api.order().await.len(), 2);

    let mut other = Api {
        property: api.new_property(&api.ana).await,
        ana: api.ana.clone(),
        pool: api.pool.clone(),
        router: api.router.clone(),
        context: api.context.clone(),
        members: api.members.clone(),
        storage: api.storage.clone(),
        owners: api.owners.clone(),
    };
    let (status, elsewhere) = other.send_as(&api.ana, keys, jpg(10, 10)).await;
    assert_eq!(status, 201, "{elsewhere}");
    assert_ne!(id_of(&elsewhere["data"]), id_of(&first.1["data"]));
    other.ana = other.person(Uuid::now_v7(), &[READ, WRITE]);
    other.property = other.new_property(&other.ana).await;
    assert_eq!(other.send_as(&other.ana, keys, jpg(10, 10)).await.0, 201);
}

#[sqlx::test(migrations = false)]
async fn photos_sent_together_keep_the_order_the_person_chose(pool: PgPool) {
    let api = Api::new(&pool).await;
    let batch_id = Uuid::now_v7();
    let send = |place: i16| {
        let bytes = jpg(10 + u32::from(place.unsigned_abs()), 10);
        api.send_as(&api.ana, (Uuid::now_v7(), batch_id, place), bytes)
    };
    let answers = tokio::join!(send(5), send(2), send(4), send(1), send(3));
    let by_place = [answers.3, answers.1, answers.4, answers.2, answers.0];
    let expected = by_place.map(|(status, sent)| {
        assert_eq!(status, 201, "{sent}");
        id_of(&sent["data"])
    });
    assert_eq!(api.order().await, expected);
}

#[sqlx::test(migrations = false)]
async fn what_is_refused_leaves_no_photo_and_no_file(pool: PgPool) {
    let api = Api::new(&pool).await;
    let mut lying = b"\x89PNG\r\n\x1a\n".to_vec();
    lying.extend(jpg(10, 10));
    for (bytes, message) in [
        (b"%PDF-1.7".to_vec(), "Este arquivo não é JPG, PNG ou WebP."),
        (
            b"\0\0\0\x18ftypheic".to_vec(),
            "Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print.",
        ),
        (
            vec![0xFF; 21 * 1024 * 1024],
            "A foto passa de 20 MB. Envie uma versão menor ou um print dela.",
        ),
        (
            jpg_that_says(12_000, 9_000),
            "A foto é grande demais. Envie uma versão menor ou um print dela.",
        ),
        (
            png_that_says(60_000, 60_000),
            "A foto é grande demais. Envie uma versão menor ou um print dela.",
        ),
    ] {
        let (status, refused) = api.send(bytes).await;
        assert_eq!(
            (status, &refused["error"]["message"]),
            (422, &json!(message))
        );
    }
    for place in [0, 101] {
        let keys = (Uuid::now_v7(), Uuid::now_v7(), place);
        let (status, refused) = api.send_as(&api.ana, keys, jpg(10, 10)).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!("place")));
    }
    assert!(api.files().await.is_empty());

    api.sent(lying).await;
    api.prepare_all().await;
    let shown = api.album().await["data"][0].clone();
    assert_eq!(
        (&shown["status"], &shown["is_cover"]),
        (&json!("failed"), &json!(false))
    );
    assert_eq!(api.files().await.len(), 1);

    for width in 1..40 {
        api.sent(jpg(20 + width, 10)).await;
    }
    let (status, full) = api.send(jpg(90, 10)).await;
    assert_eq!((status, &full["error"]["field"]), (422, &json!("file")));
    assert_eq!(api.files().await.len(), 40);
}

#[sqlx::test(migrations = false)]
async fn a_decoder_that_breaks_fails_one_photo_and_an_interrupted_one_is_taken_again(pool: PgPool) {
    let api = Api::new(&pool).await;
    let first = api.sent(jpg(10, 10)).await;
    assert!(api.prepare_with(Breaking).await);
    let second = api.sent(jpg(20, 10)).await;
    // Taken, and the API stopped before the end.
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    assert!(photos.take_next().await.unwrap().is_some());
    assert!(!api.prepare_with(WebpPreparer).await);
    api.run("UPDATE properties.photos SET next_attempt_at = now()")
        .await;
    api.prepare_all().await;
    let album = api.album().await;
    let shown = |index: usize| {
        (
            id_of(&album["data"][index]),
            album["data"][index]["status"].clone(),
        )
    };
    assert_eq!(shown(0), (first, json!("failed")));
    assert_eq!(shown(1), (second, json!("ready")));
    assert_eq!(album["data"][1]["is_cover"], true);

    let third = api.sent(jpg(30, 10)).await;
    for _ in 0..3 {
        assert!(photos.take_next().await.unwrap().is_some());
        api.run("UPDATE properties.photos SET next_attempt_at = now()")
            .await;
    }
    assert!(api.prepare_with(Breaking).await);
    let album = api.album().await;
    assert_eq!(id_of(&album["data"][2]), third);
    assert_eq!(album["data"][2]["status"], "failed");
}

#[sqlx::test(migrations = false)]
async fn a_photo_erased_or_whose_property_was_removed_while_it_is_prepared_records_nothing(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.sent(jpg(10, 10)).await;
    let remove = "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = id";
    api.prepare_with(Meanwhile(pool.clone(), remove)).await;
    let restore = "UPDATE properties.properties SET deleted_at = NULL, removed_by_member_id = NULL";
    api.run(restore).await;
    assert_eq!(api.album().await["data"][0]["status"], "preparing");

    api.run("UPDATE properties.photos SET next_attempt_at = now()")
        .await;
    api.prepare_with(Meanwhile(pool.clone(), "DELETE FROM properties.photos"))
        .await;
    assert_eq!(api.album().await["data"], json!([]));
    assert!(api.files().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_removed_property_takes_no_photo_and_prepares_none_until_it_is_back(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.sent(jpg(10, 10)).await;
    api.set_removed(true).await;
    assert!(!api.prepare_with(WebpPreparer).await);
    let (status, refused) = api.send(jpg(20, 10)).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    assert_eq!(
        api.call(&api.ana, "GET", &api.photos(), vec![]).await.0,
        404
    );
    assert_eq!(api.files().await.len(), 1);
    api.set_removed(false).await;
    api.prepare_all().await;
    assert_eq!(api.album().await["data"][0]["status"], "ready");
}

#[sqlx::test(migrations = false)]
async fn an_anonymized_property_takes_no_photo_and_prepares_none(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.sent(jpg(10, 10)).await;
    api.run(
        "UPDATE properties.properties SET status = 'off_market', title_is_manual = false, \
         registry_number = NULL, anonymized_at = now()",
    )
    .await;
    assert!(!api.prepare_with(WebpPreparer).await);
    let (status, refused) = api.send(jpg(20, 10)).await;
    let answer = (status, &refused["error"]["code"]);
    assert_eq!(answer, (409, &json!("refused")));
    assert_eq!(api.files().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_order_is_one_and_the_first_ready_photo_is_the_cover(pool: PgPool) {
    let api = Api::new(&pool).await;
    let first = api.sent(jpg(10, 10)).await;
    let second = api.sent(jpg(20, 10)).await;
    api.prepare_all().await;
    let failed = api.sent(jpg(30, 10)).await;
    api.prepare_with(Breaking).await;
    let covers = async || {
        let (status, list) = api.call(&api.ana, "GET", "/properties", vec![]).await;
        assert_eq!(status, 200, "{list}");
        let album = api.album().await;
        let shown = album["data"].as_array().unwrap().iter();
        let marked: Vec<_> = shown
            .filter(|photo| photo["is_cover"] == true)
            .cloned()
            .collect();
        assert_eq!(marked.len(), 1);
        assert_eq!(list["data"][0]["cover"], marked[0]);
        id_of(&marked[0])
    };
    assert_eq!(covers().await, first);

    let uri = format!("{}/order", api.photos());
    let order = async |version: &Value, ids: &[&String]| {
        let body = json!({ "version": version, "photo_ids": ids });
        api.json(&api.ana, "PUT", &uri, body).await
    };
    let version = api.album().await["meta"]["version"].clone();
    let wanted = [&failed, &second, &first];
    let (status, ordered) = order(&version, &wanted).await;
    assert_eq!(status, 200, "{ordered}");
    assert_eq!(api.order().await, wanted.map(String::clone));
    assert_eq!(covers().await, second);

    assert_eq!(order(&version, &wanted).await.0, 409);
    let version = ordered["meta"]["version"].clone();
    let unknown = Uuid::now_v7().to_string();
    for ids in [
        &[&failed, &second][..],
        &[&failed, &second, &second],
        &[&failed, &second, &unknown],
        &[],
    ] {
        let (status, refused) = order(&version, ids).await;
        assert_eq!(
            (status, &refused["error"]["field"]),
            (422, &json!("photo_ids"))
        );
    }
    let fourth = api.sent(jpg(40, 10)).await;
    assert_eq!(order(&version, &wanted).await.0, 409);
    let version = api.album().await["meta"]["version"].clone();
    let removed = format!("{}/{fourth}", api.photos());
    assert_eq!(api.call(&api.ana, "DELETE", &removed, vec![]).await.0, 204);
    assert_eq!(
        order(&version, &[&failed, &second, &first, &fourth])
            .await
            .0,
        409
    );
    assert_eq!(api.order().await, wanted.map(String::clone));
}

#[sqlx::test(migrations = false)]
async fn a_photo_is_captioned_prepared_again_and_erased_with_every_version(pool: PgPool) {
    let api = Api::new(&pool).await;
    let first = api.sent(jpg(700, 10)).await;
    let second = api.sent(jpg(20, 10)).await;
    api.prepare_with(Breaking).await;
    api.prepare_all().await;
    let uri = format!("{}/{first}", api.photos());

    for (caption, expected) in [
        (json!("  Sala  "), json!("Sala")),
        (json!("á".repeat(120)), json!("á".repeat(120))),
        (json!(""), Value::Null),
        (json!("Varanda"), json!("Varanda")),
        (Value::Null, Value::Null),
    ] {
        let body = json!({ "caption": caption });
        let (status, saved) = api.json(&api.ana, "PATCH", &uri, body).await;
        assert_eq!((status, &saved["data"]["caption"]), (200, &expected));
    }
    for caption in [json!("a".repeat(121)), json!("a\nb")] {
        let body = json!({ "caption": caption });
        let (status, refused) = api.json(&api.ana, "PATCH", &uri, body).await;
        assert_eq!(
            (status, &refused["error"]["field"]),
            (422, &json!("caption"))
        );
    }
    let (status, _) = api.json(&api.ana, "PATCH", &uri, json!({})).await;
    assert_eq!(status, 422);

    let again = format!("{uri}/preparation");
    let (status, waiting) = api.call(&api.ana, "POST", &again, vec![]).await;
    assert_eq!(
        (status, &waiting["data"]["status"]),
        (200, &json!("preparing"))
    );
    api.prepare_all().await;
    let (status, ready) = api.call(&api.ana, "POST", &again, vec![]).await;
    assert_eq!((status, &ready["data"]["status"]), (200, &json!("ready")));
    assert_eq!(api.files().await.len(), 4 + 2);

    let elsewhere = api.new_property(&api.ana).await;
    let wrong = format!("{elsewhere}/photos/{first}");
    assert_eq!(api.call(&api.ana, "DELETE", &wrong, vec![]).await.0, 404);
    assert_eq!(api.call(&api.ana, "DELETE", &uri, vec![]).await.0, 204);
    assert_eq!(api.call(&api.ana, "DELETE", &uri, vec![]).await.0, 404);
    assert_eq!(api.order().await, [second]);
    assert_eq!(api.files().await.len(), 2);

    let audits: Vec<(String, String)> = sqlx::query_as(
        "SELECT payload->>'action', (payload->'changes')::text FROM kernel.outbox \
         WHERE payload->>'entity' = 'property_photo' AND payload->>'entity_id' = $1 ORDER BY id",
    )
    .bind(&first)
    .fetch_all(&pool)
    .await
    .unwrap();
    let actions: Vec<_> = audits.iter().map(|(action, _)| action.as_str()).collect();
    assert_eq!(
        actions,
        [
            "created", "updated", "updated", "updated", "updated", "updated", "updated", "deleted"
        ]
    );
    for (_, changes) in &audits {
        assert!(!changes.contains("Sala") && !changes.contains("Varanda"));
    }
}

#[sqlx::test(migrations = false)]
async fn uploads_at_the_same_time_never_pass_the_space_of_the_account_or_of_the_server(
    pool: PgPool,
) {
    let photo = i64::try_from(jpg(30, 10).len()).unwrap() + 6_100_000;
    let (ample, tight) = (100 * photo, 2 * photo + 1_000_000);
    for (space, accounts, code) in [
        (photo_space(tight, ample, 50), 1, "photo_space_full"),
        (photo_space(ample, tight, 50), 3, "photo_server_full"),
    ] {
        let api = Api::with_space(&pool, space).await;
        let mut senders = vec![];
        for account in 0..6 {
            let who = match account % accounts {
                0 => api.ana.clone(),
                _ => api.person(Uuid::now_v7(), &[READ, WRITE]),
            };
            let property = api.new_property(&who).await;
            let key = Uuid::now_v7();
            let uri = format!("{property}/photos?action_id={key}&batch_id={key}&place=1");
            senders.push((who, uri));
        }
        let [a, b, c, d, e, f] = &senders[..] else {
            panic!("six senders");
        };
        let send =
            async |(who, uri): &(Actor, String)| api.call(who, "POST", uri, jpg(30, 10)).await;
        let answers: [(u16, Value); 6] =
            tokio::join!(send(a), send(b), send(c), send(d), send(e), send(f)).into();
        let saved = answers.iter().filter(|(status, _)| *status == 201).count();
        assert_eq!(saved, 2, "{code}");
        for (status, refused) in answers.iter().filter(|(status, _)| *status != 201) {
            let answer = (*status, &refused["error"]["code"]);
            assert_eq!(answer, (409, &json!(code)));
        }
        let mut files = 0;
        let mut seen = BTreeSet::new();
        for (who, _) in &senders {
            if seen.insert(who.workspace_id()) {
                let listed = api.storage.list(who.workspace_id(), "property-photos");
                files += listed.await.unwrap().len();
            }
        }
        assert_eq!(files, 2, "{code}");
        api.run("DELETE FROM properties.photos").await;
    }
}

#[sqlx::test(migrations = false)]
async fn a_disk_almost_full_takes_no_photo_and_a_removed_photo_gives_its_space_back(pool: PgPool) {
    let api = Api::with_space(&pool, photo_space(10_000_000_000, 20_000_000_000, 20)).await;
    let (status, refused) = api.send(jpg(30, 10)).await;
    let answer = (status, &refused["error"]["code"]);
    assert_eq!(answer, (409, &json!("photo_server_full")));
    assert!(api.files().await.is_empty());

    let api = Api::with_space(&pool, photo_space(6_500_000, 20_000_000_000, 50)).await;
    let sent = api.sent(jpg(30, 10)).await;
    assert_eq!(api.send(jpg(40, 10)).await.0, 409);
    let uri = format!("{}/{sent}", api.photos());
    assert_eq!(api.call(&api.ana, "DELETE", &uri, vec![]).await.0, 204);
    api.sent(jpg(40, 10)).await;
    assert!(api.prepare_with(WebpPreparer).await);
    api.sent(jpg(50, 10)).await;
}

#[derive(Default)]
struct Alerts(Mutex<Vec<SpaceWarning>>);

#[async_trait]
impl SpaceAlert for Alerts {
    async fn send(&self, warning: SpaceWarning) -> Result<(), UseCaseError> {
        self.0.lock().unwrap().push(warning);
        Ok(())
    }
}

#[sqlx::test(migrations = false)]
async fn the_operator_is_told_when_the_photos_reach_80_percent_and_when_the_disk_is_filling_up(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.sent(jpg(30, 10)).await;
    api.run("UPDATE properties.photos SET size_bytes = 5000000, versions_bytes = 3000000")
        .await;
    for (total, free_percent, told) in [
        (10_000_000, 50, (1, 0)),
        (10_100_000, 50, (0, 0)),
        (100_000_000, 25, (0, 0)),
        (100_000_000, 24, (0, 1)),
        (10_000_000, 24, (1, 1)),
    ] {
        let space = photo_space(total, total, free_percent);
        let photos = PostgresPhotoRepository::new(pool.clone(), space.clone());
        let alerts = Arc::new(Alerts::default());
        let watch = WatchPhotoSpaceUseCase::new(Arc::new(photos), space, alerts.clone());
        watch.handle().await.unwrap();
        let sent = alerts.0.lock().unwrap();
        let of_photos = SpaceWarning::Photos {
            used_bytes: 8_000_000,
            total_bytes: total,
        };
        let photos = sent.iter().filter(|one| **one == of_photos).count();
        assert_eq!(
            (photos, sent.len() - photos),
            told,
            "{total} {free_percent}"
        );
    }

    // The copies of the photos of who left take the space of the server until they arrive.
    api.run(
        "WITH package AS (INSERT INTO properties.departure_packages (id, workspace_id, departure_id, property_id, \
         content, checked_at) VALUES (uuidv7(), uuidv7(), uuidv7(), uuidv7(), 'x', now()) RETURNING id), \
         copied (kind, width, size) AS (VALUES ('photo', NULL, 300000), ('photo_version', 480, 200000), \
         ('document', NULL, 700000)) \
         INSERT INTO properties.departure_package_files (id, workspace_id, package_id, kind, of_id, width, details, \
         storage_key, sha256, size_bytes) SELECT uuidv7(), uuidv7(), package.id, kind, uuidv7(), width, 'x', \
         uuidv7()::text, decode(repeat('ab', 32), 'hex'), size FROM package, copied",
    )
    .await;
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    assert_eq!(photos.used_bytes().await.unwrap(), 8_500_000);
    api.run("UPDATE properties.departure_package_files SET arrived_at = now()")
        .await;
    assert_eq!(photos.used_bytes().await.unwrap(), 8_000_000);
}

#[sqlx::test(migrations = false)]
async fn the_cleanup_erases_only_old_files_that_no_photo_points_to(pool: PgPool) {
    let api = Api::new(&pool).await;
    let kept = api.sent(jpg(30, 10)).await;
    api.prepare_all().await;
    let in_use = api.files().await;
    assert!(!in_use.is_empty(), "{kept}");
    let bia = api.person(Uuid::now_v7(), &[READ, WRITE]);
    api.new_property(&bia).await;
    let file = |hours: i64| {
        let at = clock::now() - time::Duration::hours(hours);
        let seconds = at.unix_timestamp().unsigned_abs();
        Uuid::new_v7(Timestamp::from_unix(NoContext, seconds, 0))
    };
    let (old, recent) = (file(2), file(0));
    let put = async |workspace_id: Uuid, key: &str| {
        let stored = api.storage.put(workspace_id, key, vec![1], "image/webp");
        stored.await.unwrap();
    };
    let [ana, bia] = [api.ana.workspace_id(), bia.workspace_id()];
    let left = [
        format!("property-photos/{old}/original"),
        format!("property-photos/{old}/320.webp"),
    ];
    let stays = [
        format!("property-photos/{recent}/original"),
        "property-photos/unknown/original".to_string(),
        format!("contact-documents/{old}.pdf"),
    ];
    for key in left.iter().chain(&stays) {
        put(ana, key).await;
        put(bia, key).await;
    }
    // The row is as old as the file that no photo points to.
    let [as_old, of_photo] = [file(3), Uuid::parse_str(&kept).unwrap()];
    put(ana, &format!("property-photos/{as_old}/original")).await;
    sqlx::query("UPDATE properties.photos SET file_id = $1 WHERE id = $2")
        .bind(as_old)
        .bind(of_photo)
        .execute(&pool)
        .await
        .unwrap();

    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    let clean_up = CleanUpPhotosUseCase::new(Arc::new(photos), api.storage.clone());
    clean_up.handle().await.unwrap();

    for workspace_id in [ana, bia] {
        for key in &left {
            assert!(api.storage.get(workspace_id, key).is_none(), "{key}");
        }
        for key in &stays {
            assert!(api.storage.get(workspace_id, key).is_some(), "{key}");
        }
    }
    let original = format!("property-photos/{as_old}/original");
    assert!(api.storage.get(ana, &original).is_some());
}

#[sqlx::test(migrations = false)]
async fn each_route_is_closed_to_another_account_an_agency_and_who_has_no_permission(pool: PgPool) {
    let api = Api::new(&pool).await;
    let photo = api.sent(jpg(10, 10)).await;
    api.prepare_all().await;
    let before = (api.album().await.to_string(), api.files().await);
    let workspace_id = api.ana.workspace_id();
    let all = [READ, WRITE, MANAGE];
    let bia = api.person(Uuid::now_v7(), &all);
    let agency = actor(Uuid::now_v7(), &all).in_agency(Uuid::now_v7());
    let finance = api.person(workspace_id, &[]);
    let reader = api.person(workspace_id, &[READ]);
    let photos = api.photos();
    let one = format!("{photos}/{photo}");
    let order = json!({ "version": 1, "photo_ids": [photo] });
    let order = order.to_string().into_bytes();
    let keys = format!("action_id={photo}&batch_id={photo}&place=1");
    for (method, uri, body, is_write) in [
        ("GET", photos.clone(), vec![], false),
        ("POST", format!("{photos}?{keys}"), jpg(20, 10), true),
        ("PUT", format!("{photos}/order"), order, true),
        (
            "PATCH",
            one.clone(),
            br#"{"caption":"Texto"}"#.to_vec(),
            true,
        ),
        ("POST", format!("{one}/preparation"), vec![], true),
        ("DELETE", one.clone(), vec![], true),
    ] {
        let reads = if is_write { 403 } else { 200 };
        for (who, expected) in [
            (&bia, 404),
            (&agency, 404),
            (&finance, 403),
            (&reader, reads),
        ] {
            let (status, answer) = api.call(who, method, &uri, body.clone()).await;
            assert_eq!(status, expected, "{method} {uri} {answer}");
        }
    }
    assert_eq!((api.album().await.to_string(), api.files().await), before);
    let of_bia = api.storage.list(bia.workspace_id(), "property-photos");
    assert!(of_bia.await.unwrap().is_empty());
}

/// Records the photo and answers with an error, as when the connection falls at the end.
struct LosesTheAnswer(PostgresPhotoRepository);

#[async_trait]
impl PhotoRepository for LosesTheAnswer {
    async fn album(&self, account: Uuid, owner: PhotoOwner) -> Result<PhotoAlbum, UseCaseError> {
        self.0.album(account, owner).await
    }
    async fn check_room(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
    ) -> Result<Registered, UseCaseError> {
        self.0.check_room(writer, photo).await
    }
    async fn register(
        &self,
        writer: &Writer<'_>,
        photo: &Photo,
        audit: OutboxEvent,
    ) -> Result<Registered, UseCaseError> {
        self.0.register(writer, photo, audit).await?;
        Err(UseCaseError::Internal("the connection fell".into()))
    }
    async fn covers(
        &self,
        _: SeenBy,
        _: PhotoKind,
        _: &[Uuid],
    ) -> Result<Vec<Photo>, UseCaseError> {
        unimplemented!()
    }
    async fn reorder(
        &self,
        _: &Writer<'_>,
        _: PhotoOwner,
        _: PhotoOrder,
        _: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        unimplemented!()
    }
    async fn set_caption(
        &self,
        _: &Writer<'_>,
        _: &Photo,
        _: Option<String>,
        _: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        unimplemented!()
    }
    async fn prepare_again(
        &self,
        _: &Writer<'_>,
        _: &Photo,
        _: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        unimplemented!()
    }
    async fn remove(&self, _: &Writer<'_>, _: &Photo, _: OutboxEvent) -> Result<(), UseCaseError> {
        unimplemented!()
    }
    async fn take_next(&self) -> Result<Option<TakenPhoto>, UseCaseError> {
        unimplemented!()
    }
    async fn record_versions(
        &self,
        _: &Photo,
        _: &[PreparedVersion],
    ) -> Result<Recorded, UseCaseError> {
        unimplemented!()
    }
    async fn postpone(&self, _: &Photo) -> Result<(), UseCaseError> {
        unimplemented!()
    }
    async fn record_failure(&self, _: &Photo) -> Result<(), UseCaseError> {
        unimplemented!()
    }
    async fn used_bytes(&self) -> Result<i64, UseCaseError> {
        unimplemented!()
    }
    async fn workspace_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        unimplemented!()
    }
    async fn logo_versions(
        &self,
        _: Uuid,
    ) -> Result<HashMap<Uuid, PhotoLogoVersions>, UseCaseError> {
        unimplemented!()
    }
    async fn logo(&self, _: Uuid) -> Result<PhotoLogo, UseCaseError> {
        unimplemented!()
    }
    async fn logo_progress(&self, _: Uuid, _: i32) -> Result<LogoProgress, UseCaseError> {
        unimplemented!()
    }
    async fn change_logo(
        &self,
        _: &Actor,
        _: &PhotoLogoChange,
        _: OutboxEvent,
    ) -> Result<Option<String>, UseCaseError> {
        unimplemented!()
    }
}

/// Refuses every key that has this text, until it is empty.
struct FailingStorage(Arc<InMemoryStorage>, Mutex<&'static str>);

impl FailingStorage {
    fn check(&self, key: &str) -> Result<(), UseCaseError> {
        let part = *self.1.lock().unwrap();
        match !part.is_empty() && key.contains(part) {
            true => Err(UseCaseError::ExternalService("storage".into())),
            false => Ok(()),
        }
    }
}

#[async_trait]
impl Storage for FailingStorage {
    async fn put(
        &self,
        account: Uuid,
        key: &str,
        bytes: Vec<u8>,
        kind: &str,
    ) -> Result<(), UseCaseError> {
        self.check(key)?;
        self.0.put(account, key, bytes, kind).await
    }
    async fn read(&self, account: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.check(key)?;
        self.0.read(account, key).await
    }
    async fn presigned_get(
        &self,
        account: Uuid,
        key: &str,
        lasts: Duration,
    ) -> Result<String, UseCaseError> {
        self.0.presigned_get(account, key, lasts).await
    }
    async fn delete(&self, account: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.check(key)?;
        self.0.delete(account, key).await
    }
    async fn list(&self, account: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.0.list(account, folder).await
    }
}

#[sqlx::test(migrations = false)]
async fn a_photo_recorded_whose_answer_was_lost_keeps_its_file(pool: PgPool) {
    let api = Api::new(&pool).await;
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    let desk = PhotoDesk {
        property_desk: PropertyDesk::new(
            Arc::new(PostgresPropertyRepository::new(pool.clone())),
            api.members.clone(),
        ),
        photo_repository: Arc::new(LosesTheAnswer(photos)),
        is_delivery_paused: false,
        storage: api.storage.clone(),
        photo_limits: Arc::new(WebpPreparer),
    };
    let router = router(desk).layer(Extension(api.ana.clone()));
    let key = Uuid::now_v7();
    let uri = format!("{}?action_id={key}&batch_id={key}&place=1", api.photos());
    let request = Request::post(uri).body(Body::from(jpg(10, 10))).unwrap();
    assert_eq!(router.oneshot(request).await.unwrap().status(), 500);
    assert_eq!(api.files().await.len(), 1);

    let (status, again) = api.send_as(&api.ana, (key, key, 1), jpg(10, 10)).await;
    assert_eq!(status, 201, "{again}");
    api.prepare_all().await;
    let album = api.album().await;
    assert_eq!(album["data"].as_array().unwrap().len(), 1);
    assert_eq!(album["data"][0]["status"], "ready");
}

struct FallsWhenItLooks;

impl PhotoLimits for FallsWhenItLooks {
    fn is_too_large(&self, _: &PhotoFile) -> bool {
        panic!("a defect of the decoder")
    }
}

#[sqlx::test(migrations = false)]
async fn a_photo_that_makes_the_decoder_fall_is_refused_and_leaves_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let desk = PhotoDesk {
        photo_limits: Arc::new(FallsWhenItLooks),
        ..crate::infra::http::photo_desk(&api.context)
    };
    let router = router(desk).layer(Extension(api.ana.clone()));
    let key = Uuid::now_v7();
    let uri = format!("{}?action_id={key}&batch_id={key}&place=1", api.photos());
    let request = Request::post(uri).body(Body::from(jpg(10, 10))).unwrap();
    let answer = router.oneshot(request).await.unwrap();
    assert_eq!(answer.status(), 422);
    let refused = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
    let refused: Value = serde_json::from_slice(&refused).unwrap();
    assert_eq!(refused["error"]["field"], "file");
    assert_eq!(
        refused["error"]["message"],
        "Não foi possível ler esta foto. Envie outra versão ou um print dela."
    );
    assert!(api.order().await.is_empty() && api.files().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_same_key_twice_at_the_same_time_gives_one_photo_and_one_file(pool: PgPool) {
    let api = Api::new(&pool).await;
    let keys = (Uuid::now_v7(), Uuid::now_v7(), 1);
    let send = || api.send_as(&api.ana, keys, jpg(10, 10));
    let (first, second) = tokio::join!(send(), send());
    assert_eq!((first.0, second.0), (201, 201));
    assert_eq!(id_of(&first.1["data"]), id_of(&second.1["data"]));
    assert_eq!((api.order().await.len(), api.files().await.len()), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn two_photos_at_the_same_time_never_pass_40(pool: PgPool) {
    let api = Api::new(&pool).await;
    for width in 1..40 {
        api.sent(jpg(10 + width, 10)).await;
    }
    let (first, second) = tokio::join!(api.send(jpg(80, 10)), api.send(jpg(90, 10)));
    let mut answers = [first, second];
    answers.sort_by_key(|(status, _)| *status);
    let [(saved, _), (refused, reason)] = &answers;
    assert_eq!((*saved, *refused), (201, 422), "{reason}");
    assert_eq!(reason["error"]["field"], "file");
    assert_eq!((api.order().await.len(), api.files().await.len()), (40, 40));
}

#[sqlx::test(migrations = false)]
async fn a_storage_that_fails_is_waited_for_and_never_fails_the_photo(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.sent(jpg(700, 10)).await;
    let storage = Arc::new(FailingStorage(api.storage.clone(), Mutex::new("640.webp")));
    let photos = Arc::new(PostgresPhotoRepository::new(pool.clone(), ample_space()));
    let prepare = PreparePhotoUseCase::new(photos, storage.clone(), Arc::new(WebpPreparer));
    let waits = async || -> f64 {
        let seconds =
            "SELECT extract(epoch FROM next_attempt_at - now())::float8 FROM properties.photos";
        sqlx::query_scalar(seconds).fetch_one(&pool).await.unwrap()
    };
    let now = "UPDATE properties.photos SET next_attempt_at = now()";
    for (part, age, expected) in [
        (
            "640.webp",
            "UPDATE properties.photos SET updated_at = now()",
            60.0,
        ),
        (
            "original",
            "UPDATE properties.photos SET updated_at = now() - interval '10 minutes'",
            600.0,
        ),
        (
            "original",
            "UPDATE properties.photos SET updated_at = now() - interval '9 hours'",
            3600.0,
        ),
        (
            "640.webp",
            "UPDATE properties.photos SET updated_at = now()",
            60.0,
        ),
        (
            "640.webp",
            "UPDATE properties.photos SET updated_at = now()",
            60.0,
        ),
    ] {
        *storage.1.lock().unwrap() = part;
        api.run(age).await;
        api.run(now).await;
        assert!(
            !prepare.handle().await.unwrap(),
            "the next one is not for now"
        );
        let waited = waits().await;
        assert!(
            (expected - 20.0..=expected + 20.0).contains(&waited),
            "{waited}"
        );
        assert!(!prepare.handle().await.unwrap());
    }
    assert_eq!(api.album().await["data"][0]["status"], "preparing");

    *storage.1.lock().unwrap() = "";
    api.run(now).await;
    assert!(prepare.handle().await.unwrap());
    assert_eq!(api.album().await["data"][0]["status"], "ready");
    assert_eq!(api.files().await.len(), 4);
}

#[sqlx::test(migrations = false)]
async fn a_photo_without_its_original_fails_at_once(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.sent(jpg(10, 10)).await;
    for key in api.files().await {
        let erased = api.storage.delete(api.ana.workspace_id(), &key);
        erased.await.unwrap();
    }
    assert!(api.prepare_with(WebpPreparer).await);
    assert_eq!(api.album().await["data"][0]["status"], "failed");
}

#[sqlx::test(migrations = false)]
async fn a_file_that_does_not_leave_never_stops_the_cleanup_of_the_others(pool: PgPool) {
    let api = Api::new(&pool).await;
    let at = (clock::now() - time::Duration::hours(2)).unix_timestamp();
    let old = Timestamp::from_unix(NoContext, at.unsigned_abs(), 0);
    let folder = format!("property-photos/{}", Uuid::new_v7(old));
    for name in ["320.webp", "640.webp", "original"] {
        let key = format!("{folder}/{name}");
        let stored = api
            .storage
            .put(api.ana.workspace_id(), &key, vec![1], "image/webp");
        stored.await.unwrap();
    }
    let storage = FailingStorage(api.storage.clone(), Mutex::new("640.webp"));
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    let clean_up = CleanUpPhotosUseCase::new(Arc::new(photos), Arc::new(storage));
    clean_up.handle().await.unwrap();
    assert_eq!(
        api.files().await,
        BTreeSet::from([format!("{folder}/640.webp")])
    );
}
