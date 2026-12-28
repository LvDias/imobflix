use super::*;

/// The same photos, now of a new development or of a floor plan of one.
struct Scene {
    api: Api,
    development: String,
    floor_plan: String,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        Self::with_space(pool, ample_space()).await
    }

    async fn with_space(pool: &PgPool, space: PhotoSpace) -> Self {
        let api = Api::with_space(pool, space).await;
        let development = new_development(&api, &api.ana, "Residencial Inventado").await;
        let floor_plan = new_floor_plan(&api, &development, "2 quartos").await;
        Self {
            api,
            development,
            floor_plan,
        }
    }

    fn at_development(&mut self) -> &Api {
        self.api.property.clone_from(&self.development);
        &self.api
    }

    fn at_floor_plan(&mut self) -> &Api {
        self.api.property.clone_from(&self.floor_plan);
        &self.api
    }

    async fn read(&self, uri: &str) -> Value {
        let (status, answer) = self.api.call(&self.api.ana, "GET", uri, vec![]).await;
        assert_eq!(status, 200, "{uri} {answer}");
        answer
    }

    async fn remove_floor_plan(&self) {
        let uri = format!("{}?version=1", self.floor_plan);
        let (status, answer) = self.api.call(&self.api.ana, "DELETE", &uri, vec![]).await;
        assert_eq!(status, 204, "{answer}");
    }
}

pub(super) async fn new_development(api: &Api, who: &Actor, name: &str) -> String {
    let body = json!({ "action_id": Uuid::now_v7(), "name": name,
        "developer_name": "Construtora Exemplo", "category": "apartment", "state": "GO",
        "city": "Goiânia", "district": "Setor Bueno" });
    let (status, created) = api.json(who, "POST", "/developments", body).await;
    assert_eq!(status, 201, "{created}");
    format!("/developments/{}", id_of(&created["data"]))
}

pub(super) async fn new_floor_plan(api: &Api, development: &str, name: &str) -> String {
    let plans = format!("{development}/floor-plans");
    let body = json!({ "action_id": Uuid::now_v7(), "floor_plan": { "name": name,
        "category": "apartment", "availability": "available" } });
    let (status, added) = api.json(&api.ana, "POST", &plans, body).await;
    assert_eq!(status, 201, "{added}");
    format!("{plans}/{}", id_of(&added["data"]))
}

/// By its route, while an image of it is being prepared.
struct RemovesTheFloorPlan(Arc<Scene>);

impl PhotoPreparer for RemovesTheFloorPlan {
    fn prepare(
        &self,
        original: Vec<u8>,
        kind: PhotoKind,
        logo: Option<Vec<u8>>,
    ) -> Result<Vec<PreparedVersion>, UnreadablePhoto> {
        tokio::runtime::Handle::current().block_on(self.0.remove_floor_plan());
        WebpPreparer.prepare(original, kind, logo)
    }
}

fn refused(answer: &(u16, Value)) -> (u16, &str) {
    let message = answer.1["error"]["message"].as_str();
    (answer.0, message.unwrap_or_default())
}

#[sqlx::test(migrations = false)]
async fn each_owner_has_its_own_photos_order_and_captions(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    for of_floor_plan in [false, true] {
        let api = match of_floor_plan {
            false => scene.at_development(),
            true => scene.at_floor_plan(),
        };
        // The same two images are in both, and never twice in one.
        let first = api.sent(jpg(10, 10)).await;
        let second = api.sent(jpg(20, 10)).await;
        assert_eq!(api.send(jpg(10, 10)).await.0, 409);
        api.prepare_all().await;
        assert_eq!(api.order().await, [first.clone(), second.clone()]);

        let album = api.album().await;
        let order = json!({ "version": album["meta"]["version"], "photo_ids": [second, first] });
        let uri = format!("{}/order", api.photos());
        let (status, ordered) = api.json(&api.ana, "PUT", &uri, order.clone()).await;
        assert_eq!(status, 200, "{ordered}");
        assert_eq!(ordered["data"][0]["is_cover"], true);
        assert_eq!(api.order().await, [second.clone(), first.clone()]);
        assert_eq!(api.json(&api.ana, "PUT", &uri, order).await.0, 409);

        let one = format!("{}/{first}", api.photos());
        let caption = json!({ "caption": "Perspectiva" });
        let (status, saved) = api.json(&api.ana, "PATCH", &one, caption).await;
        assert_eq!(
            (status, &saved["data"]["caption"]),
            (200, &json!("Perspectiva"))
        );
        let again = format!("{one}/preparation");
        assert_eq!(api.call(&api.ana, "POST", &again, vec![]).await.0, 200);
        assert_eq!(api.call(&api.ana, "DELETE", &one, vec![]).await.0, 204);
        assert_eq!(api.order().await, [second]);
    }
    assert_eq!(scene.api.files().await.len(), 4);
}

#[sqlx::test(migrations = false)]
async fn the_audit_says_what_has_the_photo_and_never_its_caption(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let api = scene.at_floor_plan();
    let photo = api.sent(jpg(10, 10)).await;
    let uri = format!("{}/{photo}", api.photos());
    let caption = json!({ "caption": "Perspectiva" });
    assert_eq!(api.json(&api.ana, "PATCH", &uri, caption).await.0, 200);
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT payload::text FROM kernel.outbox WHERE payload::text LIKE '%development_photo%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 2);
    let floor_plan = scene.floor_plan.split('/').next_back().unwrap();
    for event in events {
        assert!(event.contains(floor_plan), "{event}");
        assert!(!event.contains("Perspectiva"), "{event}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_refusals_say_image_here_and_photo_in_a_property(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let property = scene.api.property.clone();
    for (uri, word, there) in [
        (property, "foto", "neste imóvel"),
        (scene.development.clone(), "imagem", "neste empreendimento"),
        (scene.floor_plan.clone(), "imagem", "nesta planta"),
    ] {
        scene.api.property = uri;
        let api = &scene.api;
        let large = api.send(vec![0xFF; 21 * 1024 * 1024]).await;
        assert_eq!(
            refused(&large),
            (
                422,
                &*format!("A {word} passa de 20 MB. Envie uma versão menor ou um print dela.")
            )
        );
        let enormous = api.send(jpg_that_says(12_000, 9_000)).await;
        assert_eq!(
            refused(&enormous),
            (
                422,
                &*format!("A {word} é grande demais. Envie uma versão menor ou um print dela.")
            )
        );
        api.sent(jpg(10, 10)).await;
        let same = api.send(jpg(10, 10)).await;
        assert_eq!(
            refused(&same),
            (409, &*format!("Esta {word} já está {there}."))
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_floor_plan_has_5_images_and_a_development_40_that_do_not_count_together(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    for (most, there) in [(5, "nesta planta"), (40, "neste empreendimento")] {
        let api = match most {
            5 => scene.at_floor_plan(),
            _ => scene.at_development(),
        };
        for width in 1..=most {
            api.sent(jpg(20 + width, 10)).await;
        }
        let full = api.send(jpg(90, 10)).await;
        let message =
            format!("Já são {most} imagens {there}. Remova alguma antes de enviar outra.");
        assert_eq!(refused(&full), (422, &*message));
        assert_eq!(full.1["error"]["field"], "file");
    }
    assert_eq!(scene.api.files().await.len(), 45);
}

#[sqlx::test(migrations = false)]
async fn the_cover_and_the_counts_are_the_real_ones(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let has_no_photos = |answer: &Value| {
        let missing = answer["data"]["missing"].as_array().unwrap();
        missing.contains(&json!("photos"))
    };
    let api = scene.at_floor_plan();
    let drawing = api.sent(jpg(10, 10)).await;
    api.sent(jpg(20, 10)).await;
    api.prepare_all().await;
    // The drawings of the floor plans are not photos of the development.
    let shown = scene.read(&scene.development).await;
    let plan = &shown["data"]["floor_plans"][0];
    assert_eq!(id_of(&plan["cover"]), drawing);
    assert_eq!(plan["photos_count"], 2);
    assert!(has_no_photos(&shown));
    let list = scene.read("/developments").await;
    assert_eq!(list["data"][0]["cover"], Value::Null);

    let api = scene.at_development();
    let photo = api.sent(jpg(10, 10)).await;
    api.prepare_all().await;
    let shown = scene.read(&scene.development).await;
    assert!(!has_no_photos(&shown));
    let list = scene.read("/developments").await;
    assert_eq!(id_of(&list["data"][0]["cover"]), photo);

    let uri = format!("{}/availability", scene.floor_plan);
    let body = json!({ "version": 1, "availability": "few_units" });
    let (status, saved) = scene.api.json(&scene.api.ana, "PUT", &uri, body).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(id_of(&saved["data"]["cover"]), drawing);
    assert_eq!(saved["data"]["photos_count"], 2);
}

#[sqlx::test(migrations = false)]
async fn a_removed_development_takes_no_image_until_it_is_back(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    scene.at_floor_plan().sent(jpg(10, 10)).await;
    let api = scene.at_development();
    api.sent(jpg(10, 10)).await;
    api.set_removed(true).await;
    assert!(!api.prepare_with(WebpPreparer).await);
    for uri in [scene.development.clone(), scene.floor_plan.clone()] {
        scene.api.property = uri;
        let api = &scene.api;
        let late = api.send(jpg(20, 10)).await;
        assert_eq!(late.1["error"]["code"], "refused", "{late:?}");
        assert_eq!(
            refused(&late),
            (
                409,
                "Este empreendimento foi removido e não recebe mais imagens."
            )
        );
        let read = api.call(&api.ana, "GET", &api.photos(), vec![]).await;
        assert_eq!(read.0, 404);
    }
    assert_eq!(scene.api.files().await.len(), 2);
    let api = scene.at_development();
    api.set_removed(false).await;
    api.prepare_all().await;
    assert_eq!(api.album().await["data"][0]["status"], "ready");
    let api = scene.at_floor_plan();
    assert_eq!(api.album().await["data"][0]["status"], "ready");
}

#[sqlx::test(migrations = false)]
async fn a_removed_floor_plan_loses_its_images_and_only_them(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    scene.at_development().sent(jpg(10, 10)).await;
    let api = scene.at_floor_plan();
    api.sent(jpg(10, 10)).await;
    api.prepare_all().await;
    api.sent(jpg(20, 10)).await;
    scene.remove_floor_plan().await;
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
    let api = scene.at_development();
    let versions = api.album().await["data"][0]["versions"].clone();
    let kept = 1 + versions.as_array().unwrap().len();
    assert_eq!(api.files().await.len(), kept);

    let late = scene.at_floor_plan().send(jpg(30, 10)).await;
    assert_eq!(
        refused(&late),
        (409, "Esta planta foi removida e não recebe mais imagens.")
    );
    assert_eq!(scene.api.files().await.len(), kept);
}

#[sqlx::test(migrations = false)]
async fn a_floor_plan_removed_while_its_image_is_prepared_leaves_no_file(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let kept = scene.at_development().sent(jpg(10, 10)).await;
    scene.api.prepare_all().await;
    let files = scene.api.files().await;
    scene.at_floor_plan().sent(jpg(10, 10)).await;
    let scene = Arc::new(scene);
    let prepared = scene.api.prepare_with(RemovesTheFloorPlan(scene.clone()));
    prepared.await;
    let left: Vec<String> = sqlx::query_scalar("SELECT id::text FROM properties.photos")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [kept]);
    assert_eq!(scene.api.files().await, files);
}

#[sqlx::test(migrations = false)]
async fn a_floor_plan_and_a_photo_are_reached_only_in_what_has_them(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let drawing = scene.at_floor_plan().sent(jpg(10, 10)).await;
    let api = &scene.api;
    let other = new_development(api, &api.ana, "Outro Inventado").await;
    let plan_id = scene.floor_plan.split('/').next_back().unwrap();
    let elsewhere = format!("{other}/floor-plans/{plan_id}/photos");
    let keys = format!("action_id={drawing}&batch_id={drawing}&place=1");
    for (method, uri) in [
        ("GET", elsewhere.clone()),
        ("POST", format!("{elsewhere}?{keys}")),
        ("DELETE", format!("{elsewhere}/{drawing}")),
        ("DELETE", format!("{}/photos/{drawing}", scene.development)),
    ] {
        let (status, answer) = api.call(&api.ana, method, &uri, jpg(20, 10)).await;
        assert_eq!(status, 404, "{method} {uri} {answer}");
    }
    assert_eq!(api.order().await, [drawing]);
}

#[sqlx::test(migrations = false)]
async fn each_route_is_closed_to_who_may_not_use_it(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    for of_floor_plan in [false, true] {
        let api = match of_floor_plan {
            false => scene.at_development(),
            true => scene.at_floor_plan(),
        };
        let photo = api.sent(jpg(10, 10)).await;
        api.prepare_all().await;
        let before = (api.album().await.to_string(), api.files().await);
        let all = [READ, WRITE, MANAGE];
        let bia = api.person(Uuid::now_v7(), &all);
        let agency = actor(Uuid::now_v7(), &all).in_agency(Uuid::now_v7());
        let finance = api.person(api.ana.workspace_id(), &[]);
        let reader = api.person(api.ana.workspace_id(), &[READ]);
        let photos = api.photos();
        let one = format!("{photos}/{photo}");
        let order = json!({ "version": 1, "photo_ids": [photo] }).to_string();
        let keys = format!("action_id={photo}&batch_id={photo}&place=1");
        let caption = br#"{"caption":"Texto"}"#.to_vec();
        for (method, uri, body, is_write) in [
            ("GET", photos.clone(), vec![], false),
            ("POST", format!("{photos}?{keys}"), jpg(20, 10), true),
            ("PUT", format!("{photos}/order"), order.into_bytes(), true),
            ("PATCH", one.clone(), caption, true),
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
    }
}

#[sqlx::test(migrations = false)]
async fn the_space_is_one_with_the_photos_of_the_properties(pool: PgPool) {
    // Room for one that waits, whoever has it, and for the ready ones, which take little.
    let mut scene = Scene::with_space(&pool, photo_space(7_000_000, 20_000_000_000, 50)).await;
    scene.api.sent(jpg(30, 10)).await;
    let drawing = scene.at_floor_plan().send(jpg(30, 10)).await;
    assert_eq!(
        (drawing.0, &drawing.1["error"]["code"]),
        (409, &json!("photo_space_full"))
    );
    assert!(refused(&drawing).1.contains("imagens"));
    let api = scene.at_development();
    assert_eq!(api.send(jpg(30, 10)).await.0, 409);
    api.prepare_all().await;
    api.sent(jpg(30, 10)).await;
    assert_eq!(api.send(jpg(40, 10)).await.0, 409);
}

#[sqlx::test(migrations = false)]
async fn the_cleanup_reaches_an_account_that_has_only_developments(pool: PgPool) {
    let api = Api::new(&pool).await;
    let bia = api.person(Uuid::now_v7(), &[READ, WRITE]);
    new_development(&api, &bia, "Residencial Inventado").await;
    let at = clock::now() - time::Duration::hours(2);
    let seconds = at.unix_timestamp().unsigned_abs();
    let old = Uuid::new_v7(Timestamp::from_unix(NoContext, seconds, 0));
    let key = format!("property-photos/{old}/original");
    let account = bia.workspace_id();
    let stored = api.storage.put(account, &key, vec![1], "image/webp");
    stored.await.unwrap();
    let photos = PostgresPhotoRepository::new(pool.clone(), ample_space());
    let clean_up = CleanUpPhotosUseCase::new(Arc::new(photos), api.storage.clone());
    clean_up.handle().await.unwrap();
    assert!(api.storage.get(account, &key).is_none());
}
