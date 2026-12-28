use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Actor, Channel, Storage};
use time::Duration;
use tower::ServiceExt;

use super::super::ownership::{erase_owner, move_owner};
use super::*;
use crate::application::repositories::traits::ChosenPhoto;
use crate::application::usecases::catalogue_desk::SaveOfferRequest;
use crate::application::usecases::property::{MANAGE, READ, WRITE};
use crate::application::usecases::site_listing::save::SaveSiteListingRequest;
use crate::infra::http::photo::tests::Api;
use crate::{PublishedListings, SiteListingUseCases, published_listings, site_listings};

const SITE: &str = "workspace:write";
const WHOLE: [&str; 6] = [
    READ,
    WRITE,
    MANAGE,
    SITE,
    "customer:document",
    "customer:read",
];
const PDF: &[u8] = b"%PDF-1.7 inventado";

struct Scene {
    api: Api,
    ana: Actor,
    desk: CatalogueDeskUseCases,
    panel: SiteListingUseCases,
    public: PublishedListings,
    rui: Uuid,
    lia: Uuid,
}

fn everyone() -> Option<OfferAudience> {
    Some(OfferAudience::Everyone)
}

fn chosen(readers: &[Uuid]) -> Option<OfferAudience> {
    Some(OfferAudience::Chosen(readers.to_vec()))
}

fn in_days(days: i64) -> String {
    (today() + Duration::days(days)).to_string()
}

fn field<T>(answer: Result<T, UseCaseError>) -> String {
    match answer.err() {
        Some(UseCaseError::Validation { field, .. }) => field.unwrap_or_default(),
        Some(other) => panic!("{other}"),
        None => panic!("it was accepted"),
    }
}

fn is_conflict<T>(answer: Result<T, UseCaseError>) -> bool {
    matches!(answer.err(), Some(UseCaseError::Conflict(_)))
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let ana = api.person(Uuid::now_v7(), &WHOLE);
        let account = ana.workspace_id();
        let [rui, lia] = ["Rui Inventado", "Lia Vizinha"].map(|name| api.owners.add(account, name));
        Self {
            desk: catalogue_desk(&api.context),
            panel: site_listings(&api.context),
            public: published_listings(api.pool.clone(), api.storage.clone()),
            api,
            ana,
            rui,
            lia,
        }
    }

    fn account(&self) -> Uuid {
        self.ana.workspace_id()
    }

    async fn one<T>(&self, sql: &'static str, id: Uuid) -> T
    where
        T: Send + Unpin + for<'r> sqlx::Decode<'r, Postgres> + sqlx::Type<Postgres>,
    {
        let one = sqlx::query_scalar(sql).bind(id);
        one.fetch_one(&self.api.pool).await.unwrap()
    }

    async fn run(&self, sql: &'static str, id: Uuid) {
        let run = sqlx::query(sql).bind(id).execute(&self.api.pool).await;
        run.unwrap();
    }

    async fn send(&self, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.api.json(&self.ana, method, uri, body).await;
        assert!(status < 300, "{method} {uri}: {answer}");
        answer["data"].clone()
    }

    fn data(changes: Value) -> Value {
        let mut body = json!({ "purpose": "sale_and_rent", "category": "apartment",
            "state": "GO", "city": "Goiânia", "district": "Setor Bueno", "bedrooms": 3,
            "sale_price_cents": 65_000_000, "rent_cents": 250_000,
            "street": "Rua das Palmeiras Inventadas", "number": "1482" });
        let changes = changes.as_object().unwrap().clone();
        body.as_object_mut().unwrap().extend(changes);
        body
    }

    async fn change(&self, id: Uuid, changes: Value) {
        let mut body = Self::data(changes);
        body["version"] = json!(self.version(id).await);
        self.send("PATCH", &format!("/properties/{id}"), body).await;
    }

    async fn status(&self, id: Uuid, status: &str) {
        let body = json!({ "version": self.version(id).await, "status": status });
        self.send("PUT", &format!("/properties/{id}/status"), body)
            .await;
    }

    async fn version(&self, id: Uuid) -> i64 {
        self.one(
            "SELECT version FROM properties.properties WHERE id = $1",
            id,
        )
        .await
    }

    async fn owners(&self, id: Uuid, contact_ids: &[Uuid]) {
        let body = json!({ "version": self.version(id).await, "contact_ids": contact_ids });
        self.send("PUT", &format!("/properties/{id}/owners"), body)
            .await;
    }

    fn terms(&self, starts: i64, changes: Value) -> Value {
        let mut terms = json!({ "purpose": "sale", "signer_ids": [self.rui],
            "given_to": "Imobiliária Inventada", "is_exclusive": false,
            "starts_on": in_days(starts), "has_no_end": true });
        let changes = changes.as_object().unwrap().clone();
        terms.as_object_mut().unwrap().extend(changes);
        terms
    }

    async fn authorize(&self, id: Uuid, terms: Value) -> Value {
        let mut form =
            format!("--limit\r\ncontent-disposition: form-data; name=\"terms\"\r\n\r\n{terms}\r\n")
                .into_bytes();
        form.extend(
            b"--limit\r\ncontent-disposition: form-data; name=\"file\"; filename=\"inventada.pdf\"\r\n\r\n",
        );
        form.extend(PDF);
        form.extend(b"\r\n--limit--\r\n");
        let action_id = Uuid::now_v7();
        let request = Request::builder()
            .method("POST")
            .uri(format!(
                "/properties/{id}/authorizations?action_id={action_id}"
            ))
            .header("content-type", "multipart/form-data; boundary=limit")
            .body(Body::from(form))
            .unwrap();
        self.answer(request).await
    }

    async fn replace_file(&self, id: Uuid, one: &Value) -> Value {
        let (authorization, version) = (one["id"].as_str().unwrap(), &one["version"]);
        let request = Request::builder()
            .method("POST")
            .uri(format!(
                "/properties/{id}/authorizations/{authorization}/file?version={version}&replaces_file=true"
            ))
            .header("x-file-name", "nova.pdf")
            .body(Body::from(PDF))
            .unwrap();
        self.answer(request).await
    }

    async fn answer(&self, request: Request<Body>) -> Value {
        let router = self.api.router.clone().layer(Extension(self.ana.clone()));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        assert!(status < 300, "{body}");
        body["data"].clone()
    }

    async fn correct(&self, id: Uuid, one: &Value, terms: Value) -> Value {
        let uri = format!(
            "/properties/{id}/authorizations/{}",
            one["id"].as_str().unwrap()
        );
        let body = json!({ "version": one["version"], "terms": terms });
        self.send("PUT", &uri, body).await
    }

    /// A ready one, with its files.
    async fn photo(&self, property_id: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, \
             batch_id, batch_place, position, status, caption, content_type, sha256, size_bytes, versions_bytes, \
             version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at) \
             SELECT $1, $2, $3, $1, $1, $1, $1, 1, 1 + count(*), 'ready', 'Sala', 'image/jpeg', \
             sha256($1::text::bytea), 10, 10, '{320,640}', '{240,480}', 1, now(), now(), now() \
             FROM properties.photos WHERE property_id = $3",
        )
        .bind(id)
        .bind(self.account())
        .bind(property_id)
        .execute(&self.api.pool)
        .await
        .unwrap();
        for width in [320, 640] {
            let key = format!("property-photos/{id}/{width}.webp");
            let storage = &self.api.storage;
            let put = storage.put(self.account(), &key, id.as_bytes().to_vec(), "image/webp");
            put.await.unwrap();
        }
        id
    }

    /// For sale and for rent, of two owners, with one photo and an authorization of 10 days ago.
    async fn property(&self) -> (Uuid, Value) {
        let mut body = Self::data(json!({}));
        body["action_id"] = json!(Uuid::now_v7());
        let created = self.send("POST", "/properties", body).await;
        let id: Uuid = created["id"].as_str().unwrap().parse().unwrap();
        self.owners(id, &[self.rui, self.lia]).await;
        self.photo(id).await;
        let given = self.authorize(id, self.terms(-10, json!({}))).await;
        (id, given)
    }

    async fn row(&self, id: Uuid) -> DeskRow {
        let draft = self.desk.get_draft.handle(&self.ana, id).await;
        draft.unwrap().row.row
    }

    /// With every photo, and the version of now.
    async fn request(
        &self,
        id: Uuid,
        is_on_site: bool,
        audience: Option<OfferAudience>,
    ) -> SaveOfferRequest {
        let draft = self.desk.get_draft.handle(&self.ana, id).await.unwrap();
        let photos = draft.copy.photos.iter().map(|photo| ChosenPhoto {
            photo_id: photo.photo.record().id,
            caption: None,
        });
        let photos: Vec<ChosenPhoto> = photos.collect();
        SaveOfferRequest {
            copy: SaveSiteListingRequest {
                property_id: id,
                version: draft.row.row.version,
                source_hash: draft.copy.source_hash,
                title: None,
                description: Some("Claro e ventilado.".into()),
                seen_photo_ids: photos.iter().map(|photo| photo.photo_id).collect(),
                photos,
                is_checked: true,
                accepts_findings: false,
                keeps_new_photos: false,
            },
            is_on_site,
            audience,
            confirms_partners: true,
        }
    }

    async fn save(&self, id: Uuid, is_on_site: bool, audience: Option<OfferAudience>) -> DeskRow {
        let request = self.request(id, is_on_site, audience).await;
        let saved = self.desk.save.handle(&self.ana, request).await;
        saved.unwrap().row
    }

    async fn offered(&self) -> (Uuid, Value, Uuid) {
        let (id, given) = self.property().await;
        let row = self.save(id, false, everyone()).await;
        assert_eq!(row.holds, []);
        (id, given, row.offer.unwrap().offer_id)
    }

    fn viewer(&self, reader: Uuid) -> CatalogueViewer {
        CatalogueViewer::admitted(reader, vec![self.account(), reader])
    }

    async fn ask(&self, offer_id: Uuid, reader: Uuid) -> Result<i64, UseCaseError> {
        open_access(&self.api.pool, &self.viewer(reader), offer_id).await
    }

    async fn number(&self, offer_id: Uuid, reader: Uuid) -> (i64, Option<Cause>) {
        let number = access_number(&self.api.pool, offer_id, reader, today()).await;
        let number = number.unwrap().unwrap();
        (number.epoch, number.cause)
    }

    /// On the site, and offered in the catalogue.
    async fn places(&self, id: Uuid) -> (bool, bool) {
        let sql = "SELECT code_number FROM properties.properties WHERE id = $1";
        let code: i32 = self.one(sql, id).await;
        let is_on_site = self.public.find(self.account(), code).await.unwrap();
        let row = self.row(id).await;
        assert_eq!(row.is_on_site, is_on_site.is_some());
        (row.is_on_site, row.offer.is_some())
    }

    async fn told(&self, kind: &str) -> Vec<Value> {
        let told = sqlx::query_scalar(
            "SELECT payload FROM kernel.outbox WHERE event_type = $1 ORDER BY occurred_at, id",
        );
        told.bind(kind).fetch_all(&self.api.pool).await.unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn each_place_shows_the_property_and_leaves_it_by_itself(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _) = scene.property().await;
    let nowhere = scene.request(id, false, None).await;
    assert_eq!(
        field(scene.desk.save.handle(&scene.ana, nowhere).await),
        "is_on_site"
    );

    let first = scene.save(id, false, everyone()).await;
    assert_eq!((first.version, scene.places(id).await), (1, (false, true)));
    let key = "SELECT public_key FROM properties.site_listing_photos WHERE property_id = $1";
    let public_key: Uuid = scene.one(key, id).await;
    let photo = scene.public.photo(public_key, 320).await.unwrap();
    assert!(
        photo.is_none(),
        "a photo only of the catalogue is on the site"
    );
    let named = "SELECT count(*) FROM properties.catalogue_offer_photos WHERE property_id = $1";
    assert_eq!(scene.one::<i64>(named, id).await, 1);

    let both = scene.save(id, true, everyone()).await;
    assert_eq!(both.offer, first.offer);
    assert_eq!(scene.places(id).await, (true, true));
    assert_eq!(scene.one::<Uuid>(key, id).await, public_key);

    let version = both.version;
    let off = scene.panel.take_off.handle(&scene.ana, id, version).await;
    off.unwrap();
    assert_eq!(scene.places(id).await, (false, true));

    let again = scene.save(id, true, everyone()).await;
    let out = scene.desk.take_out.handle(&scene.ana, id, again.version);
    let out = out.await.unwrap().row;
    assert_eq!((out.offer, out.version), (None, again.version + 1));
    assert_eq!(scene.places(id).await, (true, false));
    assert_eq!(scene.one::<Uuid>(key, id).await, public_key);

    let new = scene.save(id, true, everyone()).await;
    assert_ne!(new.offer, first.offer);
    scene.save(id, true, None).await;
    assert_eq!(scene.places(id).await, (true, false));
    let closed =
        [first.offer, new.offer].map(|offer| json!({ "offer_id": offer.unwrap().offer_id }));
    assert_eq!(scene.told("property.offer_closed").await, closed);
}

#[sqlx::test(migrations = false)]
async fn a_save_that_read_no_text_keeps_the_last_check_and_what_is_new_since_then(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _, _) = scene.offered().await;
    let news = async || {
        let draft = scene.desk.get_draft.handle(&scene.ana, id).await;
        let row = draft.unwrap().copy.row;
        (row.has_changed_text, row.new_photos)
    };
    let check = "SELECT concat_ws(' ', checked_at, checked_by_member_id, encode(source_text_hash, 'hex')) \
         FROM properties.site_listings WHERE property_id = $1";
    assert_eq!(news().await, (false, 0));
    // Somebody else made the last check.
    scene
        .run(
            "UPDATE properties.site_listings SET checked_by_member_id = gen_random_uuid() WHERE property_id = $1",
            id,
        )
        .await;
    let first = scene.request(id, false, everyone()).await.copy.photos;
    scene
        .change(id, json!({ "description": "Outro texto de dentro." }))
        .await;
    scene.photo(id).await;
    assert_eq!(news().await, (true, 1));

    let checked: String = scene.one(check, id).await;
    for audience in [chosen(&[Uuid::now_v7()]), everyone()] {
        let mut request = scene.request(id, false, audience).await;
        request.copy.keeps_new_photos = true;
        request.copy.photos.clone_from(&first);
        scene.desk.save.handle(&scene.ana, request).await.unwrap();
        assert_eq!(scene.one::<String>(check, id).await, checked);
        assert_eq!(news().await, (true, 1));
    }

    let mut request = scene.request(id, false, everyone()).await;
    request.copy.photos = first;
    scene.desk.save.handle(&scene.ana, request).await.unwrap();
    assert_ne!(scene.one::<String>(check, id).await, checked);
    assert_eq!(news().await, (false, 0));

    // Who only changes who sees it does not check texts that wait for a check.
    let is_checked = "SELECT is_checked FROM properties.site_listings WHERE property_id = $1";
    scene
        .run(
            "UPDATE properties.site_listings SET is_checked = false WHERE property_id = $1",
            id,
        )
        .await;
    for keeps_new_photos in [true, false] {
        let mut request = scene.request(id, false, everyone()).await;
        request.copy.keeps_new_photos = keeps_new_photos;
        scene.desk.save.handle(&scene.ana, request).await.unwrap();
        assert_eq!(scene.one::<bool>(is_checked, id).await, !keeps_new_photos);
    }
}

#[sqlx::test(migrations = false)]
async fn the_second_tab_is_refused_by_every_write_of_the_offer(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, given) = scene.property().await;
    let one = scene.request(id, false, everyone()).await;
    let other = scene.request(id, false, everyone()).await;
    let save = &scene.desk.save;
    let (one, other) = tokio::join!(save.handle(&scene.ana, one), save.handle(&scene.ana, other));
    assert_ne!(one.is_ok(), other.is_ok());
    assert!(is_conflict(one) || is_conflict(other));

    let old = scene.request(id, false, everyone()).await;
    let version = old.copy.version;
    scene.save(id, false, chosen(&[Uuid::now_v7()])).await;
    assert!(is_conflict(scene.desk.save.handle(&scene.ana, old).await));
    let out = scene.desk.take_out.handle(&scene.ana, id, version).await;
    assert!(is_conflict(out));
    let off = scene.panel.take_off.handle(&scene.ana, id, version).await;
    assert!(is_conflict(off));

    // A form that showed the first authorization does not confirm the second one.
    let old = scene.request(id, false, everyone()).await;
    scene.replace_file(id, &given).await;
    assert!(is_conflict(scene.desk.save.handle(&scene.ana, old).await));

    // After it was taken out and offered again, no old version comes back.
    let old = scene.row(id).await.version;
    let out = scene.desk.take_out.handle(&scene.ana, id, old).await;
    out.unwrap();
    scene.save(id, false, everyone()).await;
    let out = scene.desk.take_out.handle(&scene.ana, id, old).await;
    assert!(is_conflict(out));
}

#[sqlx::test(migrations = false)]
async fn another_owner_address_or_authorization_raises_the_number_of_every_reader(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, given, offer_id) = scene.offered().await;
    let (_, _, untouched) = scene.offered().await;
    let readers = [Uuid::now_v7(), Uuid::now_v7()];
    for reader in readers {
        for offer in [offer_id, untouched] {
            assert_eq!(scene.ask(offer, reader).await.unwrap(), 0);
        }
    }
    let numbers = async || {
        let [one, other] = readers;
        let one = scene.number(offer_id, one).await;
        assert_eq!(one, scene.number(offer_id, other).await);
        one
    };

    scene
        .change(id, json!({ "sale_price_cents": 60_000_000, "bedrooms": 2 }))
        .await;
    scene.status(id, "reserved").await;
    assert_eq!(numbers().await, (0, None));

    let mut expected = 0;
    let mut data = json!({});
    for (part, value) in [
        ("street", json!("Rua Outra Inventada")),
        ("number", json!("9")),
        ("complement", json!("Fundos")),
        ("block", json!("B")),
        ("unit", json!("302")),
        ("floor", json!(3)),
        ("zip_code", json!("74000000")),
        ("condominium_name", json!("Residencial Inventado")),
        ("district", json!("Setor Oeste")),
    ] {
        data[part] = value;
        scene.change(id, data.clone()).await;
        expected += 1;
        assert_eq!(numbers().await, (expected, Some(Cause::Address)), "{part}");
        scene.change(id, data.clone()).await;
        assert_eq!(numbers().await.0, expected, "{part} again");
    }

    scene.owners(id, &[scene.rui]).await;
    let owner = Some(Cause::AuthorizationOrOwner);
    assert_eq!(numbers().await, (expected + 1, owner));

    let before = numbers().await.0;
    let rent = scene.terms(-1, json!({ "purpose": "rent" }));
    scene.authorize(id, rent).await;
    scene.authorize(id, scene.terms(-20, json!({}))).await;
    scene.authorize(id, scene.terms(5, json!({}))).await;
    assert_eq!(numbers().await.0, before, "none of them took the place");

    scene.replace_file(id, &given).await;
    assert!(numbers().await.0 > before);
    assert!(
        scene
            .row(id)
            .await
            .holds
            .contains(&OfferHold::PartnersNotConfirmed)
    );

    let before = numbers().await.0;
    scene.save(id, false, everyone()).await;
    assert!(numbers().await.0 > before, "confirming the other file");
    assert_eq!(scene.row(id).await.holds, []);
    let before = numbers().await.0;
    scene.save(id, false, everyone()).await;
    assert_eq!(numbers().await.0, before, "nothing else was confirmed");

    let second = scene.authorize(id, scene.terms(-1, json!({}))).await;
    assert!(numbers().await.0 > before, "another one in force");
    let before = numbers().await.0;
    // The confirmed one is back, and what was released under it is not.
    scene.correct(id, &second, scene.terms(9, json!({}))).await;
    assert!(numbers().await.0 > before);
    assert_eq!(scene.row(id).await.holds, []);

    for reader in readers {
        assert_eq!(scene.number(untouched, reader).await, (0, None));
    }
    let told = scene.told("property.offer_access_ended").await;
    let last = told.last().unwrap();
    assert_eq!(last["offer_id"], json!(offer_id));
    assert_eq!(last["epoch"], json!(numbers().await.0));
    assert_eq!(last["cause"], "authorization_or_owner");
    let keys: Vec<&String> = last.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["cause", "epoch", "offer_id", "reader_workspace_id"]);
}

/// By the customers, which write in the transaction that they open.
#[sqlx::test(migrations = false)]
async fn a_merge_and_an_erasure_of_an_owner_raise_the_number(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, _, offer_id) = scene.offered().await;
    let reader = Uuid::now_v7();
    scene.ask(offer_id, reader).await.unwrap();
    let (account, now) = (scene.account(), clock::now());
    let bia = scene.api.owners.add(account, "Bia Inventada");

    let mut tx = pool.begin().await.unwrap();
    let merged = move_owner(&mut tx, account, [bia, scene.lia], now).await;
    merged.unwrap();
    tx.commit().await.unwrap();
    let owner = Some(Cause::AuthorizationOrOwner);
    assert_eq!(scene.number(offer_id, reader).await, (1, owner));

    let mut tx = pool.begin().await.unwrap();
    erase_owner(&mut tx, account, bia, now).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(scene.number(offer_id, reader).await, (2, owner));

    // Of the only one who is left: the offer is closed, and there is no number.
    let mut tx = pool.begin().await.unwrap();
    let erased = erase_owner(&mut tx, account, scene.rui, now).await;
    assert_eq!(erased.unwrap().ids.len(), 1);
    tx.commit().await.unwrap();
    let number = access_number(&pool, offer_id, reader, today()).await;
    assert_eq!(number.unwrap(), None);
}

#[sqlx::test(migrations = false)]
async fn only_who_leaves_the_audience_loses_the_address(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _, offer_id) = scene.offered().await;
    let [bruno, eva, never] = [(); 3].map(|()| Uuid::now_v7());
    for reader in [bruno, eva] {
        scene.ask(offer_id, reader).await.unwrap();
    }
    let audience = Some(Cause::Audience);

    let row = scene.save(id, false, chosen(&[eva, never])).await;
    let mut expected = vec![eva, never];
    expected.sort_unstable();
    assert_eq!(row.offer.unwrap().audience, OfferAudience::Chosen(expected));
    assert_eq!(scene.number(offer_id, bruno).await, (1, audience));
    assert_eq!(scene.number(offer_id, eva).await, (0, None));
    let refused = scene.ask(offer_id, bruno).await;
    assert!(matches!(refused, Err(UseCaseError::NotFound(_))));

    scene.save(id, false, chosen(&[eva])).await;
    assert_eq!(
        scene.number(offer_id, bruno).await,
        (1, audience),
        "already out"
    );
    assert_eq!(scene.number(offer_id, eva).await, (0, None));

    // Back in it, the old number stays old.
    scene.save(id, false, everyone()).await;
    assert_eq!(scene.ask(offer_id, bruno).await.unwrap(), 1);
    assert_eq!(scene.told("property.offer_access_ended").await.len(), 1);

    // Its own account, and one whose captor does not take part.
    let own = open_access(&pool, &scene.viewer(scene.account()), offer_id).await;
    assert!(matches!(own, Err(UseCaseError::NotFound(_))));
    let alone = CatalogueViewer::admitted(bruno, vec![bruno]);
    let alone = open_access(&pool, &alone, offer_id).await;
    assert!(matches!(alone, Err(UseCaseError::NotFound(_))));

    let many = (0..31).map(|_| Uuid::now_v7()).collect();
    for refused in [vec![], vec![scene.account()], many] {
        let request = scene.request(id, false, chosen(&refused)).await;
        let saved = scene.desk.save.handle(&scene.ana, request).await;
        assert_eq!(field(saved), "audience");
    }
}

#[sqlx::test(migrations = false)]
async fn an_authorization_that_took_the_place_by_its_day_is_seen(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, _, offer_id) = scene.offered().await;
    let reader = Uuid::now_v7();
    scene.ask(offer_id, reader).await.unwrap();
    let had = async |asked: i64| {
        let asked = today() + Duration::days(asked);
        let number = access_number(&pool, offer_id, reader, asked).await;
        number.unwrap().unwrap().had_authorization
    };
    assert_eq!((had(-3).await, had(-11).await), (true, false));
    // Expired, it is still the same one.
    let expired = "UPDATE properties.authorizations SET ends_on = starts_on + 8 WHERE property_id = \
         (SELECT property_id FROM properties.catalogue_offers WHERE id = $1)";
    scene.run(expired, offer_id).await;
    assert!(had(-3).await);
    // As if the days had passed: no transaction of it was made today.
    let later = "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, \
         is_exclusive, starts_on, registered_by_member_id, created_at) \
         SELECT uuidv7(), workspace_id, property_id, uuidv7(), 'sale', given_to, false, \
         starts_on + 9, registered_by_member_id, now() FROM properties.authorizations WHERE property_id = \
         (SELECT property_id FROM properties.catalogue_offers WHERE id = $1)";
    scene.run(later, offer_id).await;
    assert!(!had(-3).await);
}

#[sqlx::test(migrations = false)]
async fn the_list_says_everything_that_holds_an_offer_in_the_order_of_the_screen(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _, _) = scene.offered().await;
    let (other, _) = scene.property().await;
    let page = async |filter: DeskFilter| {
        let list = scene
            .desk
            .list
            .handle(&scene.ana, filter, PageRequest::default());
        let (rows, total) = list.await.unwrap();
        assert_eq!(rows.len(), usize::try_from(total).unwrap());
        let ids = rows.into_iter().map(|one| one.row.property_id);
        ids.collect::<Vec<_>>()
    };
    let filter = |is_offered, only_ready| DeskFilter {
        is_offered,
        only_ready,
        search: None,
    };
    assert_eq!(page(filter(true, true)).await, [id]);
    assert_eq!(page(filter(false, true)).await, [other]);
    assert_eq!(scene.row(other).await.holds, [OfferHold::NotChecked]);
    let sql = "SELECT code_number FROM properties.properties WHERE id = $1";
    let code: i32 = scene.one(sql, other).await;
    let search = DeskFilter {
        search: Some(format!("IM-{code:04}")),
        ..DeskFilter::default()
    };
    assert_eq!(page(search).await, [other]);
    let codes = [code, 9999];
    let own = scene.desk.find_own.of_codes(&scene.ana, &codes);
    let own = own.await.unwrap();
    assert_eq!((own.len(), own[0].property_id), (1, other));

    scene.status(id, "off_market").await;
    scene
        .run(
            "UPDATE properties.catalogue_offers SET held_at = now(), restored_from = now() WHERE property_id = $1",
            id,
        )
        .await;
    scene
        .run(
            "UPDATE properties.site_listings SET is_checked = false WHERE property_id = $1",
            id,
        )
        .await;
    scene
        .run(
            "DELETE FROM properties.site_listing_photos WHERE property_id = $1",
            id,
        )
        .await;
    scene
        .run(
            "UPDATE properties.properties SET sale_price_cents = NULL WHERE id = $1",
            id,
        )
        .await;
    scene.run("UPDATE properties.authorizations SET storage_key = NULL, file_name = NULL, content_type = NULL, \
         size_bytes = NULL, sent_at = NULL WHERE property_id = $1", id).await;
    assert_eq!(
        scene.row(id).await.holds,
        [
            OfferHold::Restored,
            OfferHold::OffMarket,
            OfferHold::AuthorizationWithoutFile,
            OfferHold::NoPrice,
            OfferHold::NoPhoto,
            OfferHold::NotChecked,
            OfferHold::Held,
        ]
    );
    assert!(page(filter(true, true)).await.is_empty());
    assert_eq!(page(filter(true, false)).await, [id]);
}

#[sqlx::test(migrations = false)]
async fn the_offer_asks_for_the_mark_about_the_authorization_and_stops_at_200(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _) = scene.property().await;
    let mut without = scene.request(id, true, everyone()).await;
    without.confirms_partners = false;
    let refused = scene.desk.save.handle(&scene.ana, without).await;
    assert_eq!(field(refused), "confirms_partners");
    assert_eq!(scene.row(id).await.version, 0, "nothing of it was written");

    for sql in [
        "INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, \
         purpose, category, status, title, title_is_manual, guarantees, state, city, district, reference_points, \
         version, created_at, updated_at) \
         SELECT uuidv7(), $1, uuidv7(), 1000 + n, uuidv7(), 'sale', 'house', 'available', 'Casa Inventada', false, \
         '{}', 'GO', 'Goiânia', 'Centro', '{}', 1, now(), now() FROM generate_series(1, 199) AS n",
        "INSERT INTO properties.site_listings (property_id, workspace_id, code_number, is_chosen, is_checked, \
         checked_at, checked_by_member_id, seen_photo_ids, source_text_hash, category, guarantees, state, city, district, \
         published_at, changed_at, version) \
         SELECT id, workspace_id, code_number, false, true, now(), id, '{}', sha256('a'), category, '{}', state, city, \
         district, now(), now(), 1 FROM properties.properties WHERE workspace_id = $1 AND code_number > 1000",
        "INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, \
         partners_authorization_id, partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, \
         offered_at, offered_by_member_id, version) \
         SELECT uuidv7(), workspace_id, property_id, 'everyone', property_id, 'a', now(), property_id, now(), \
         property_id, 1 FROM properties.site_listings WHERE workspace_id = $1 AND code_number > 1000",
    ] {
        scene.run(sql, scene.account()).await;
    }
    scene.save(id, false, everyone()).await;
    let (other, _) = scene.property().await;
    let request = scene.request(other, true, everyone()).await;
    let full = scene.desk.save.handle(&scene.ana, request).await;
    assert!(matches!(full.err(), Some(UseCaseError::Refused(message)) if message == FULL));
    // The site counts its own 200, and has only this one.
    scene.save(other, true, None).await;
    assert_eq!(scene.places(other).await, (true, false));
    // One held and removed leaves its place, since nobody can take it out.
    let removed = "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = id \
         WHERE workspace_id = $1 AND code_number = 1001";
    scene.run(removed, scene.account()).await;
    scene.save(other, true, everyone()).await;
    assert_eq!(scene.places(other).await, (true, true));
}

#[sqlx::test(migrations = false)]
async fn who_only_reads_changes_nothing_and_another_account_finds_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _, _) = scene.offered().await;
    let version = scene.row(id).await.version;
    let account = scene.account();
    let assistant = scene.api.person(account, &[READ]);
    let list = scene.desk.list.handle(
        &assistant,
        DeskFilter {
            is_offered: true,
            ..DeskFilter::default()
        },
        PageRequest::default(),
    );
    assert_eq!(list.await.unwrap().1, 1);
    scene.desk.get_draft.handle(&assistant, id).await.unwrap();

    let whole = WHOLE.map(String::from).to_vec();
    let by_the_model = Actor::new(scene.ana.user_id(), account, whole, Channel::Assistant);
    for who in [&assistant, &by_the_model] {
        let request = scene.request(id, true, everyone()).await;
        let refused = [
            scene.desk.save.handle(who, request).await.err(),
            scene.desk.take_out.handle(who, id, version).await.err(),
            scene
                .desk
                .confirm
                .everyone(who, &[(id, version)])
                .await
                .err(),
            scene
                .desk
                .confirm
                .chosen(who, id, version, &[Uuid::now_v7()])
                .await
                .err(),
        ];
        for refused in refused {
            assert!(matches!(refused, Some(UseCaseError::Forbidden)));
        }
    }
    let stranger = scene.api.person(Uuid::now_v7(), &WHOLE);
    let request = scene.request(id, true, everyone()).await;
    let refused = [
        scene.desk.get_draft.handle(&stranger, id).await.err(),
        scene.desk.save.handle(&stranger, request).await.err(),
        scene
            .desk
            .take_out
            .handle(&stranger, id, version)
            .await
            .err(),
        scene
            .desk
            .confirm
            .everyone(&stranger, &[(id, version)])
            .await
            .err(),
    ];
    for refused in refused {
        assert!(matches!(refused, Some(UseCaseError::NotFound(_))));
    }
    assert_eq!(scene.row(id).await.version, version);
}

#[sqlx::test(migrations = false)]
async fn after_a_restore_all_are_confirmed_or_none(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let [bruno, eva] = [(); 2].map(|()| Uuid::now_v7());
    let (a, _, _) = scene.offered().await;
    let (b, _, _) = scene.offered().await;
    let (c, _, offer_c) = scene.offered().await;
    scene.ask(offer_c, bruno).await.unwrap();
    scene.save(c, false, chosen(&[bruno, eva])).await;
    sqlx::query("UPDATE properties.catalogue_offers SET restored_from = now()")
        .execute(&pool)
        .await
        .unwrap();
    let waiting = async || scene.desk.find_own.count_waiting(&scene.ana).await.unwrap();
    assert_eq!(waiting().await, 3);
    let [of_a, of_b, of_c] = [scene.row(a).await, scene.row(b).await, scene.row(c).await]
        .map(|row| (row.property_id, row.version));
    let confirm = &scene.desk.confirm;

    assert_eq!(
        field(confirm.everyone(&scene.ana, &[of_a, of_c]).await),
        "offers"
    );
    assert_eq!(field(confirm.everyone(&scene.ana, &[]).await), "offers");
    let old = confirm.everyone(&scene.ana, &[of_a, (b, of_b.1 - 1)]).await;
    assert!(is_conflict(old));
    assert_eq!(waiting().await, 3, "one refused confirms none");

    // Saving the texts of one that waits does not confirm it.
    let saved = scene.save(a, false, everyone()).await;
    assert_eq!(saved.holds, [OfferHold::Restored]);
    let rows = confirm
        .everyone(&scene.ana, &[of_b, (a, saved.version)])
        .await;
    let rows: Vec<_> = rows.unwrap().into_iter().map(|one| one.row).collect();
    assert_eq!(
        rows.iter().map(|row| row.property_id).collect::<Vec<_>>(),
        [b, a]
    );
    assert!(rows.iter().all(|row| row.holds.is_empty()));
    assert_eq!(rows[0].version, of_b.1 + 1);

    let row = confirm
        .chosen(&scene.ana, c, of_c.1, &[eva])
        .await
        .unwrap()
        .row;
    assert_eq!(
        row.offer.unwrap().audience,
        OfferAudience::Chosen(vec![eva])
    );
    assert_eq!(waiting().await, 0);
    assert_eq!(
        scene.number(offer_c, bruno).await,
        (1, Some(Cause::Audience))
    );
}

#[sqlx::test(migrations = false)]
async fn the_audit_never_says_who_was_chosen_nor_the_texts(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _) = scene.property().await;
    let bruno = Uuid::now_v7();
    let row = scene.save(id, false, chosen(&[bruno])).await;
    let out = scene.desk.take_out.handle(&scene.ana, id, row.version);
    out.await.unwrap();
    let told = scene.told("audit.recorded").await;
    let of_offer: Vec<String> = told
        .iter()
        .filter(|entry| entry["entity"] == "catalogue_offer" && entry["action"] == "updated")
        .map(Value::to_string)
        .collect();
    assert_eq!(of_offer.len(), 2);
    for entry in of_offer {
        assert!(
            !entry.contains(&bruno.to_string()) && !entry.contains("ventilado"),
            "{entry}"
        );
    }
}

/// Before the write, for one that took the place by its first day; and after it, for one that goes with its signer.
#[sqlx::test(migrations = false)]
async fn erasing_a_signer_who_is_not_an_owner_raises_the_number(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let reader = Uuid::now_v7();
    let by_lia = json!({ "signer_ids": [scene.lia] });

    // The confirmed one is of Lia, and one of Rui took its place without any transaction.
    let (back, given, offer_back) = scene.offered().await;
    let terms = scene.terms(-10, by_lia.clone());
    scene.correct(back, &given, terms).await;
    scene
        .authorize(
            back,
            scene.terms(5, json!({ "given_to": "Outra Inventada" })),
        )
        .await;
    // The confirmed one is of Rui, and an older one of Lia is under it.
    let (under, _, offer_under) = scene.offered().await;
    scene.authorize(under, scene.terms(-20, by_lia)).await;
    let mut before = Vec::new();
    for (id, offer_id) in [(back, offer_back), (under, offer_under)] {
        scene.ask(offer_id, reader).await.unwrap();
        scene.owners(id, &[scene.lia]).await;
        before.push(scene.number(offer_id, reader).await.0);
    }
    assert_eq!(before, [1, 1]);
    scene
        .run(
            "UPDATE properties.authorizations SET starts_on = starts_on - 6 \
             WHERE property_id = $1 AND given_to = 'Outra Inventada'",
            back,
        )
        .await;

    let mut tx = pool.begin().await.unwrap();
    let erased = erase_owner(&mut tx, scene.account(), scene.rui, clock::now()).await;
    let erased = erased.unwrap();
    assert_eq!((erased.ids.len(), erased.authorization_ids.len()), (0, 2));
    tx.commit().await.unwrap();

    let raised = (2, Some(Cause::AuthorizationOrOwner));
    assert_eq!(scene.number(offer_back, reader).await, raised);
    assert_eq!(scene.number(offer_under, reader).await, raised);
    assert_eq!(scene.row(back).await.holds, []);
    assert_eq!(
        scene.row(under).await.holds,
        [OfferHold::PartnersNotConfirmed]
    );
}

#[sqlx::test(migrations = false)]
async fn no_way_out_of_the_catalogue_ends_the_hold_of_our_team(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _) = scene.property().await;
    let offer = scene.save(id, true, everyone()).await.offer.unwrap();
    let hold = "UPDATE properties.catalogue_offers SET held_at = now() WHERE property_id = $1";
    scene.run(hold, id).await;
    let asked = "INSERT INTO properties.catalogue_accesses SELECT id, workspace_id, gen_random_uuid(), 0, NULL \
         FROM properties.catalogue_offers WHERE property_id = $1";
    scene.run(asked, id).await;
    let version = scene.row(id).await.version;

    let is_held = |error: Option<UseCaseError>| matches!(error, Some(UseCaseError::Refused(message)) if message == HELD);
    let out = scene.desk.take_out.handle(&scene.ana, id, version).await;
    assert!(is_held(out.err()));
    let request = scene.request(id, true, None).await;
    let saved = scene.desk.save.handle(&scene.ana, request).await;
    assert!(is_held(saved.err()));
    let row = scene.save(id, true, everyone()).await;
    assert_eq!(
        (row.offer.as_ref(), row.holds),
        (Some(&offer), vec![OfferHold::Held])
    );

    let uri = format!("/properties/{id}?version={}", scene.version(id).await);
    scene.send("DELETE", &uri, Value::Null).await;
    // The offer keeps its id, so an event of a closing that comes late would end what is asked after it comes back.
    assert_eq!(scene.told("property.offer_closed").await, [] as [Value; 0]);
    let ended = scene.told("property.offer_access_ended").await;
    assert_eq!(ended.len(), 1);
    let ended = (
        &ended[0]["offer_id"],
        &ended[0]["epoch"],
        &ended[0]["cause"],
    );
    assert_eq!(
        ended,
        (&json!(offer.offer_id), &json!(1), &json!("offer_closed"))
    );
    let body = json!({ "version": scene.version(id).await });
    scene
        .send("POST", &format!("/properties/{id}/restoration"), body)
        .await;
    assert_eq!(scene.places(id).await, (false, true));
    let row = scene.row(id).await;
    assert_eq!(row.holds, [OfferHold::NotChecked, OfferHold::Held]);
    let row = scene.save(id, false, everyone()).await;
    assert_eq!((row.offer, row.holds), (Some(offer), vec![OfferHold::Held]));

    // Once let go, the captor takes it out as any other one.
    let let_go = "UPDATE properties.catalogue_offers SET held_at = NULL WHERE property_id = $1";
    scene.run(let_go, id).await;
    let out = scene.desk.take_out.handle(&scene.ana, id, row.version);
    assert_eq!(out.await.unwrap().row.offer, None);
}

#[sqlx::test(migrations = false)]
async fn a_held_property_registered_again_is_not_offered(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (id, _, _) = scene.offered().await;
    let (again, _) = scene.property().await;
    let address = json!({ "zip_code": "74210010" });
    scene.change(id, address.clone()).await;
    scene.change(again, address).await;
    let hold = "UPDATE properties.catalogue_offers SET held_at = now() WHERE property_id = $1";
    scene.run(hold, id).await;
    let is_refused = async || {
        let request = scene.request(again, false, everyone()).await;
        let saved = scene.desk.save.handle(&scene.ana, request).await;
        matches!(saved.err(), Some(UseCaseError::Refused(message)) if message == HELD)
    };
    assert!(is_refused().await);
    let uri = format!("/properties/{id}?version={}", scene.version(id).await);
    scene.send("DELETE", &uri, Value::Null).await;
    assert!(is_refused().await);

    // At another address, by the registry number.
    let elsewhere = json!({ "zip_code": "74210010", "number": "1483" });
    scene.change(again, elsewhere).await;
    let same_number = "UPDATE properties.properties SET registry_number = 'x', registry_number_hash = sha256('x') \
         WHERE workspace_id = $1";
    scene.run(same_number, scene.account()).await;
    assert!(is_refused().await);
    let another_number =
        "UPDATE properties.properties SET registry_number_hash = sha256('y') WHERE id = $1";
    scene.run(another_number, again).await;
    assert!(!is_refused().await);
    assert_eq!(scene.places(again).await, (false, true));
}
