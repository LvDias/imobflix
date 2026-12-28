//! The logo of an account on its photos: docs/product/photo-logo.md.

use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::application::usecases::property::MANAGE_SITE;
use crate::infra::images::tests::{DRAWN, png};

const LOGO: &str = "/photo-logo";
const NOW: &str = "UPDATE properties.photos SET next_attempt_at = now()";

struct Scene {
    api: Api,
    owner: Actor,
}

fn colored(color: [u8; 3]) -> Vec<u8> {
    let logo = image::RgbImage::from_pixel(100, 100, image::Rgb(color));
    png(&logo.into())
}

fn green() -> Vec<u8> {
    colored([20, 220, 20])
}

/// Each one with its black square on the top, because a property refuses the same photo twice.
fn white() -> Vec<u8> {
    static SENT: AtomicU32 = AtomicU32::new(0);
    let square = SENT.fetch_add(1, Ordering::Relaxed) % 125;
    let photo = image::RgbImage::from_fn(1000, 600, |x, y| match (x / 8, y / 8) == (square, 0) {
        true => image::Rgb([0, 0, 0]),
        false => image::Rgb([255, 255, 255]),
    });
    let mut jpg = std::io::Cursor::new(Vec::new());
    photo.write_to(&mut jpg, image::ImageFormat::Jpeg).unwrap();
    jpg.into_inner()
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let all = [READ, WRITE, MANAGE, MANAGE_SITE];
        let owner = api.person(api.ana.workspace_id(), &all);
        Self { api, owner }
    }

    async fn change(&self, method: &str, version: i64, bytes: Vec<u8>) -> (u16, Value) {
        let uri = format!("{LOGO}?version={version}");
        self.api.call(&self.owner, method, &uri, bytes).await
    }

    async fn save(&self, version: i64, bytes: Vec<u8>) -> Value {
        let (status, saved) = self.change("PUT", version, bytes).await;
        assert_eq!(status, 200, "{saved}");
        saved["data"].clone()
    }

    /// The version of the logo, the photos that carry it and the ones that wait for it.
    async fn read(&self) -> [i64; 3] {
        let (status, read) = self.api.call(&self.owner, "GET", LOGO, vec![]).await;
        assert_eq!(status, 200, "{read}");
        ["version", "photos_total", "photos_waiting"]
            .map(|field| read["data"][field].as_i64().unwrap())
    }

    async fn failed(&self) -> i64 {
        let (_, read) = self.api.call(&self.owner, "GET", LOGO, vec![]).await;
        read["data"]["photos_failed"].as_i64().unwrap()
    }

    async fn files_of_logos(&self) -> Vec<String> {
        let account = self.owner.workspace_id();
        let files = self.api.storage.list(account, PhotoLogo::FOLDER);
        files.await.unwrap()
    }

    /// The names of the versions on screen, and the color where the logo is in the largest.
    async fn shown(&self) -> Vec<(Vec<String>, [u8; 3])> {
        let album = self.api.album().await;
        let photos = album["data"].as_array().unwrap().iter();
        let account = self.owner.workspace_id();
        photos
            .map(|photo| {
                assert_eq!(photo["status"], "ready", "{photo}");
                let versions = photo["versions"].as_array().unwrap().iter();
                let keys = versions.map(|version| {
                    let url = version["url"].as_str().unwrap().split('?').next().unwrap();
                    let key = url.strip_prefix(&format!("memory://{account}/"));
                    key.unwrap().to_owned()
                });
                let keys: Vec<String> = keys.collect();
                let largest = keys.last().unwrap();
                let webp = self.api.storage.get(account, largest).expect(largest);
                let opened = image::load_from_memory(&webp).unwrap().to_rgb8();
                let color = opened.get_pixel(930, 530).0;
                let names = keys.iter().map(|key| key.rsplit('/').next().unwrap());
                (names.map(str::to_owned).collect(), color)
            })
            .collect()
    }

    async fn every_photo_shows(&self, logo_version: i64, color: [u8; 3]) {
        let ending = match logo_version {
            0 => ".webp".to_owned(),
            version => format!("-{version}.webp"),
        };
        for (names, shown) in self.shown().await {
            assert_eq!(
                names,
                ["320", "640", "1000"].map(|width| format!("{width}{ending}"))
            );
            let far = shown.iter().zip(color).any(|(a, b)| a.abs_diff(b) > 14);
            assert!(!far, "{shown:?} is not {color:?}");
        }
    }

    /// Two hours after the last change of the photos.
    async fn clean_up_later(&self) {
        self.api
            .run("UPDATE properties.photos SET updated_at = now() - interval '2 hours'")
            .await;
        self.clean_up().await;
    }

    async fn clean_up(&self) {
        let photos = PostgresPhotoRepository::new(self.api.pool.clone(), ample_space());
        let clean_up = CleanUpPhotosUseCase::new(Arc::new(photos), self.api.storage.clone());
        clean_up.handle().await.unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_logo_reaches_the_old_photos_and_the_new_ones_and_leaves_them(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let api = &scene.api;
    let sent = white();
    api.sent(sent.clone()).await;
    api.prepare_all().await;
    let before = api.files().await;
    assert!(
        !api.prepare_with(Breaking).await,
        "nothing waits without a logo"
    );
    let (_, none) = api.call(&api.ana, "GET", LOGO, vec![]).await;
    assert_eq!(
        none["data"],
        json!({ "logo_url": null, "version": 0, "can_change": false, "photos_total": 1, "photos_waiting": 0, "photos_failed": 0 })
    );

    let saved = scene.save(0, green()).await;
    assert_eq!(
        (
            &saved["version"],
            &saved["can_change"],
            &saved["photos_waiting"]
        ),
        (&json!(1), &json!(true), &json!(1))
    );
    let url = saved["logo_url"].as_str().unwrap();
    assert!(
        url.contains("/photo-logos/") && url.ends_with(".png?expires_in=600"),
        "{url}"
    );
    // Until its turn it stays on the screen as it was.
    scene.every_photo_shows(0, [255; 3]).await;

    let new = api.sent(white()).await;
    assert!(api.prepare_with(WebpPreparer).await);
    let status: String = sqlx::query_scalar("SELECT status FROM properties.photos WHERE id = $1")
        .bind(new.parse::<Uuid>().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        (status.as_str(), scene.read().await),
        ("ready", [1, 2, 1]),
        "the new one first"
    );
    api.prepare_all().await;
    assert_eq!(scene.read().await, [1, 2, 0]);
    scene.every_photo_shows(1, DRAWN).await;
    // A page that is open still shows the versions without the logo: they leave later.
    scene.clean_up().await;
    assert_eq!(api.files().await.len(), 11);
    scene.clean_up_later().await;
    assert_eq!(api.files().await.len(), 8);
    scene.every_photo_shows(1, DRAWN).await;
    let originals = |files: &BTreeSet<String>| -> Vec<String> {
        let files = files.iter().filter(|key| key.ends_with("/original"));
        files.cloned().collect()
    };
    let original = &originals(&before)[0];
    let kept = api.storage.get(scene.owner.workspace_id(), original);
    assert_eq!(kept, Some(sent));

    let (status, removed) = scene.change("DELETE", 1, vec![]).await;
    assert_eq!((status, &removed["data"]["logo_url"]), (200, &Value::Null));
    assert_eq!(scene.read().await, [2, 2, 2]);
    assert!(scene.files_of_logos().await.is_empty());
    api.prepare_all().await;
    scene.clean_up_later().await;
    scene.every_photo_shows(2, [255; 3]).await;
    assert_eq!(
        (scene.read().await, api.files().await.len()),
        ([2, 2, 0], 8)
    );
    // There is none any more: nothing changes and no photo is made again.
    assert_eq!(scene.change("DELETE", 2, vec![]).await.0, 200);
    assert_eq!(scene.read().await, [2, 2, 0]);

    let audits: Vec<(String, String)> = sqlx::query_as(
        "SELECT payload->>'action', (payload->'changes')::text FROM kernel.outbox \
         WHERE payload->>'entity' = 'photo_logo' AND payload->>'entity_id' = $1 ORDER BY id",
    )
    .bind(scene.owner.workspace_id().to_string())
    .fetch_all(&pool)
    .await
    .unwrap();
    let actions: Vec<_> = audits.iter().map(|(action, _)| action.as_str()).collect();
    assert_eq!(actions, ["updated", "deleted"]);
    assert!(
        audits
            .iter()
            .all(|(_, changes)| !changes.contains("photo-logos"))
    );
}

#[sqlx::test(migrations = false)]
async fn a_change_while_a_photo_is_made_ends_with_the_last_logo(pool: PgPool) {
    let scene = Arc::new(Scene::new(&pool).await);
    for _ in 0..2 {
        scene.api.sent(white()).await;
    }
    // The logo arrives while the first, just sent, is prepared without it.
    let changing = Changing(scene.clone(), 0, green());
    assert!(scene.api.prepare_with(changing).await);
    assert_eq!(scene.read().await, [1, 1, 1]);
    // And changes again while the second gets the first one.
    let changing = Changing(scene.clone(), 1, colored([20, 20, 220]));
    assert!(scene.api.prepare_with(changing).await);
    assert_eq!(scene.read().await, [2, 2, 2]);
    // And is removed while the first is made again.
    let changing = Changing(scene.clone(), 2, vec![]);
    assert!(scene.api.prepare_with(changing).await);
    scene.api.prepare_all().await;
    assert_eq!(scene.read().await, [3, 2, 0]);
    scene.clean_up_later().await;
    scene.every_photo_shows(3, [255; 3]).await;
    assert_eq!(
        scene.api.files().await.len(),
        8,
        "nothing of another logo stays"
    );
}

/// Changes the logo, or removes it without bytes, while a photo is being prepared.
struct Changing(Arc<Scene>, i64, Vec<u8>);

impl PhotoPreparer for Changing {
    fn prepare(
        &self,
        original: Vec<u8>,
        kind: PhotoKind,
        logo: Option<Vec<u8>>,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
        let method = if self.2.is_empty() { "DELETE" } else { "PUT" };
        let changed = self.0.change(method, self.1, self.2.clone());
        let (status, answer) = tokio::runtime::Handle::current().block_on(changed);
        assert_eq!(status, 200, "{answer}");
        WebpPreparer.prepare(original, kind, logo)
    }
}

#[sqlx::test(migrations = false)]
async fn a_photo_that_cannot_be_made_again_stays_and_does_not_hold_the_others(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let api = &scene.api;
    for _ in 0..2 {
        api.sent(white()).await;
    }
    api.prepare_all().await;
    let before = api.files().await;
    scene.save(0, green()).await;
    // Its decoder breaks: it gives up at once, and the other one goes on.
    assert!(api.prepare_with(Breaking).await);
    assert_eq!((scene.read().await, scene.failed().await), ([1, 2, 1], 1));
    assert_eq!(api.files().await, before);
    scene.every_photo_shows(0, [255; 3]).await;
    api.prepare_all().await;
    assert_eq!(scene.read().await, [1, 2, 0]);
    let names: BTreeSet<_> = scene
        .shown()
        .await
        .into_iter()
        .map(|(names, _)| names)
        .collect();
    assert_eq!(names.len(), 2, "one with the logo and one as it was");
    // The cleanup leaves the one that stayed as it was, and only takes the old versions of the other.
    scene.clean_up_later().await;
    assert_eq!((api.files().await.len(), scene.shown().await.len()), (8, 2));
    assert_eq!(scene.failed().await, 1);

    // The next logo tries it again, and it was only that time.
    scene.save(1, green()).await;
    api.prepare_all().await;
    assert_eq!((scene.read().await, scene.failed().await), ([2, 2, 0], 0));
    scene.every_photo_shows(2, DRAWN).await;

    // The job dies three times in the middle of one: the fourth turn gives up without opening it.
    api.run("DELETE FROM properties.photos WHERE id = (SELECT max(id::text)::uuid FROM properties.photos)")
        .await;
    scene.save(2, colored([20, 20, 220])).await;
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    for attempts in 1..=3 {
        let taken = photos.take_next().await.unwrap().unwrap();
        assert_eq!((taken.attempts, taken.logo.version), (attempts, 3));
        assert!(photos.take_next().await.unwrap().is_none(), "it is held");
        assert_eq!(scene.read().await, [3, 1, 1]);
        api.run(NOW).await;
    }
    assert!(api.prepare_with(WebpPreparer).await);
    assert!(!api.prepare_with(WebpPreparer).await);
    assert_eq!(scene.read().await, [3, 1, 0]);
    scene.every_photo_shows(2, DRAWN).await;
}

#[sqlx::test(migrations = false)]
async fn the_storage_down_makes_it_wait_and_a_lost_logo_never_holds_a_new_photo(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let api = &scene.api;
    api.sent(white()).await;
    api.prepare_all().await;
    api.run("UPDATE properties.photos SET updated_at = now() - interval '9 days'")
        .await;
    scene.save(0, green()).await;
    let storage = Arc::new(FailingStorage(
        api.storage.clone(),
        Mutex::new("640-1.webp"),
    ));
    let photos = Arc::new(PostgresPhotoRepository::new(pool.clone(), ample_space()));
    let prepare = PreparePhotoUseCase::new(photos, storage.clone(), Arc::new(WebpPreparer));
    for part in ["640-1.webp", "/original", "photo-logos", "640-1.webp"] {
        *storage.1.lock().unwrap() = part;
        assert!(!prepare.handle().await.unwrap(), "{part}");
        assert_eq!(scene.read().await, [1, 1, 1], "{part}");
        // By its own tries, and not by the age of the photo.
        let wait =
            "SELECT extract(epoch FROM next_attempt_at - now())::float8 FROM properties.photos";
        let wait: f64 = sqlx::query_scalar(wait).fetch_one(&pool).await.unwrap();
        assert!((40.0..=80.0).contains(&wait), "{wait}");
        scene.every_photo_shows(0, [255; 3]).await;
        api.run(NOW).await;
    }
    // One version of the new logo was stored before the fall, and the cleanup may not take it.
    scene.clean_up_later().await;
    let half_made = api.files().await;
    assert!(
        half_made.iter().any(|key| key.ends_with("/320-1.webp")),
        "{half_made:?}"
    );
    *storage.1.lock().unwrap() = "";
    assert!(prepare.handle().await.unwrap());
    scene.every_photo_shows(1, DRAWN).await;
    assert_eq!(api.files().await.len(), 7);
    scene.clean_up_later().await;
    assert_eq!(api.files().await.len(), 4);
    scene.every_photo_shows(1, DRAWN).await;

    // As damaged as lost: it is not drawn, and nobody is told that it was.
    let account = scene.owner.workspace_id();
    for key in scene.files_of_logos().await {
        let damaged = api.storage.put(account, &key, vec![1], "image/png");
        damaged.await.unwrap();
    }
    api.sent(white()).await;
    api.prepare_all().await;
    // Both are on the screen, and the new one, without the logo, was tried again and given up.
    assert_eq!((scene.read().await, scene.failed().await), ([1, 2, 0], 1));
    let names: Vec<_> = scene
        .shown()
        .await
        .into_iter()
        .map(|(names, _)| names[0].clone())
        .collect();
    assert_eq!(names, ["320-1.webp", "320.webp"]);
}

#[sqlx::test(migrations = false)]
async fn only_the_photos_that_carry_it_are_made_again_and_only_of_that_account(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let property = scene.api.property.clone();
    let development = developments::new_development(&scene.api, &scene.owner, "Residencial").await;
    let plan = developments::new_floor_plan(&scene.api, &development, "2 quartos").await;
    for place in [&property, &development, &plan] {
        scene.api.property.clone_from(place);
        scene.api.sent(white()).await;
    }
    let bia = scene
        .api
        .person(Uuid::now_v7(), &[READ, WRITE, MANAGE, MANAGE_SITE]);
    scene.api.property = scene.api.new_property(&bia).await;
    let keys = (Uuid::now_v7(), Uuid::now_v7(), 1);
    assert_eq!(scene.api.send_as(&bia, keys, white()).await.0, 201);
    scene.api.prepare_all().await;

    let saved = scene.save(0, green()).await;
    assert_eq!(saved["photos_total"], 2);
    scene.api.prepare_all().await;
    let of: Vec<(Uuid, bool, i32)> = sqlx::query_as(
        "SELECT workspace_id, floor_plan_id IS NOT NULL, logo_version FROM properties.photos ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let ana = scene.owner.workspace_id();
    assert_eq!(
        of,
        [
            (ana, false, 1),
            (ana, false, 1),
            (ana, true, 0),
            (bia.workspace_id(), false, 0)
        ]
    );
    let (_, of_bia) = scene.api.call(&bia, "GET", LOGO, vec![]).await;
    assert_eq!(
        (&of_bia["data"]["version"], &of_bia["data"]["photos_total"]),
        (&json!(0), &json!(1))
    );

    // One of a removed property waits for it to come back, and does not count.
    scene.api.property = property;
    scene.save(1, green()).await;
    scene.api.set_removed(true).await;
    assert_eq!(scene.read().await, [2, 1, 1]);
    scene.api.prepare_all().await;
    assert_eq!(scene.read().await, [2, 1, 0]);
    scene.api.set_removed(false).await;
    assert_eq!(scene.read().await, [2, 2, 1]);
    scene.api.prepare_all().await;
    scene.every_photo_shows(2, DRAWN).await;
}

#[sqlx::test(migrations = false)]
async fn a_logo_is_only_changed_by_who_may_over_the_one_they_read_and_with_a_picture(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let account = scene.owner.workspace_id();
    let all = [READ, WRITE, MANAGE, MANAGE_SITE];
    let agency = scene.api.person(account, &all).in_agency(Uuid::now_v7());
    let writer = scene.api.person(account, &[READ, WRITE, MANAGE]);
    let nobody = scene.api.person(account, &[]);
    for (who, sees, changes) in [
        (&writer, 200, 403),
        (&nobody, 403, 403),
        (&agency, 404, 404),
    ] {
        for (method, uri, expected) in [
            ("GET", LOGO.to_owned(), sees),
            ("PUT", format!("{LOGO}?version=0"), changes),
            ("DELETE", format!("{LOGO}?version=0"), changes),
        ] {
            let (status, answer) = scene.api.call(who, method, &uri, green()).await;
            assert_eq!(status, expected, "{method} {answer}");
        }
    }
    for (bytes, message) in [
        (
            b"%PDF-1.7 and more".to_vec(),
            "A logo precisa ser um arquivo JPG, PNG ou WebP.",
        ),
        (
            vec![0; 5 * 1024 * 1024 + 1],
            "A logo passa de 5 MB. Envie uma versão menor.",
        ),
        (
            png_that_says(5_000, 5_000),
            "A logo é grande demais. Envie uma versão menor.",
        ),
        (
            white()[..300].to_vec(),
            "Não foi possível ler esta logo. Envie outro arquivo.",
        ),
    ] {
        let (status, refused) = scene.change("PUT", 0, bytes).await;
        let error = &refused["error"];
        assert_eq!((status, &error["field"]), (422, &json!("logo")));
        assert_eq!(error["message"], message);
    }
    assert_eq!(
        scene.api.call(&scene.owner, "PUT", LOGO, green()).await.0,
        422
    );
    assert_eq!(scene.read().await[0], 0);

    // Two people at once: one logo stays, with its file only.
    let (first, second) = tokio::join!(
        scene.change("PUT", 0, green()),
        scene.change("PUT", 0, green())
    );
    let mut statuses = [first.0, second.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
    for method in ["PUT", "DELETE"] {
        assert_eq!(scene.change(method, 0, green()).await.0, 409, "{method}");
    }
    let kept = scene.files_of_logos().await;
    assert_eq!((scene.read().await[0], kept.len()), (1, 1));
    let with_place = scene.save(1, with_place(&jpg(700, 400), 1)).await;
    assert_eq!(with_place["version"], 2);
    let files = scene.files_of_logos().await;
    assert!(
        files.len() == 1 && files != kept,
        "the replaced one was erased"
    );
    let stored = scene.api.storage.get(account, &files[0]).unwrap();
    assert!(!holds(&stored, CAMERA) && !holds(&stored, &LATITUDE));

    // With their key an agency has its own.
    let context = PropertiesContext {
        agency_properties_enabled: true,
        ..scene.api.context.clone()
    };
    let router = crate::router(&context).layer(Extension(agency));
    let request = Request::get(LOGO).body(Body::empty()).unwrap();
    assert_eq!(router.oneshot(request).await.unwrap().status(), 200);
}

#[sqlx::test(migrations = false)]
async fn the_cleanup_erases_only_the_old_logos_that_were_replaced(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.save(0, green()).await;
    let account = scene.owner.workspace_id();
    let file = |hours: i64| {
        let at = clock::now() - time::Duration::hours(hours);
        let seconds = at.unix_timestamp().unsigned_abs();
        let id = Uuid::new_v7(Timestamp::from_unix(NoContext, seconds, 0));
        format!("photo-logos/{id}.png")
    };
    let (old, recent, shown) = (file(2), file(0), file(3));
    for key in [&old, &recent, &shown] {
        let put = scene.api.storage.put(account, key, vec![1], "image/png");
        put.await.unwrap();
    }
    sqlx::query("UPDATE properties.photo_logos SET storage_key = $1")
        .bind(&shown)
        .execute(&pool)
        .await
        .unwrap();
    scene.clean_up().await;
    let left = scene.files_of_logos().await;
    assert!(!left.contains(&old) && left.contains(&recent) && left.contains(&shown));

    // As a closed account: the row is gone, and the counter still brings the cleanup here.
    scene.api.run("DELETE FROM properties.photo_logos").await;
    scene.clean_up().await;
    assert!(!scene.files_of_logos().await.contains(&shown));
}

#[sqlx::test(migrations = false)]
async fn who_ends_late_never_puts_an_older_logo_over_a_newer_one(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.api.sent(white()).await;
    scene.api.prepare_all().await;
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    scene.save(0, green()).await;
    let late = photos.take_next().await.unwrap().unwrap();
    scene.save(1, green()).await;
    let newer = photos.take_next().await.unwrap().unwrap();
    let versions = WebpPreparer.prepare(white(), PhotoKind::Property, None);
    let versions = versions.unwrap();
    for (taken, expected) in [(&newer, Recorded::Saved), (&late, Recorded::Ignored)] {
        let photo = taken.photo.with_logo(taken.logo.version);
        let recorded = photos.record_versions(&photo, &versions).await.unwrap();
        assert!(recorded == expected, "{}", taken.logo.version);
    }
    let shown: i32 = sqlx::query_scalar("SELECT logo_version FROM properties.photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((shown, scene.read().await), (2, [2, 1, 0]));
}

#[sqlx::test(migrations = false)]
async fn a_large_account_does_not_hold_another_and_a_full_disk_only_holds_the_old_photos(
    pool: PgPool,
) {
    let mut scene = Scene::new(&pool).await;
    scene.api.sent(white()).await;
    let all = [READ, WRITE, MANAGE, MANAGE_SITE];
    let bia = scene.api.person(Uuid::now_v7(), &all);
    scene.api.property = scene.api.new_property(&bia).await;
    let keys = (Uuid::now_v7(), Uuid::now_v7(), 1);
    assert_eq!(scene.api.send_as(&bia, keys, white()).await.0, 201);
    scene.api.prepare_all().await;
    scene
        .api
        .run(
            "INSERT INTO properties.photos SELECT made.* FROM properties.photos ph, generate_series(1, 30) n, \
             jsonb_populate_record(ph, jsonb_build_object('id', uuidv7(), 'file_id', uuidv7(), \
             'action_id', uuidv7(), 'batch_id', uuidv7(), 'position', ph.position + n, \
             'sha256', '\\x' || encode(sha256(uuidv7()::text::bytea), 'hex'))) made",
        )
        .await;
    scene.save(0, green()).await;
    let uri = format!("{LOGO}?version=0");
    assert_eq!(scene.api.call(&bia, "PUT", &uri, green()).await.0, 200);

    let full = photo_space(10_000_000_000, 20_000_000_000, 24);
    let on_a_full_disk = PostgresPhotoRepository::new(pool.clone(), full);
    assert!(on_a_full_disk.take_next().await.unwrap().is_none());
    // Each has 31, so one of them alone would fill the 30 turns only by a chance of one in 500 million.
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    let mut served = BTreeSet::new();
    for _ in 0..30 {
        let taken = photos.take_next().await.unwrap().unwrap();
        served.insert(taken.photo.record().workspace_id);
    }
    assert_eq!(served.len(), 2);
}
