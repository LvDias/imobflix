use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

use serde_json::{Value, json};
use shared_kernel::{Actor, Storage, UseCaseError, clock};
use sqlx::PgPool;
use time::Duration;
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::NoSubscriber;
use tracing::{Dispatch, Event, Metadata, Subscriber};

use super::super::ownership::erase_owner;
use super::super::site_listing_copy::PRIVATE;
use super::*;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::ChosenPhoto;
use crate::application::usecases::property::{MANAGE, READ, WRITE};
use crate::application::usecases::site_listing::save::SaveSiteListingRequest;
use crate::application::usecases::site_listing::{ListingRowView, SiteListingUseCases};
use crate::infra::http::photo::tests::Api;
use crate::{PublishedListings, published_listings, site_listings};

const SITE: &str = "workspace:write";
/// From and to which day, counted from today.
type Period = (Option<i32>, Option<i32>);
const OWN: Period = (None, None);

/// With only one, what another test ran first without a subscriber is never counted.
static SECOND_DISPATCH: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(NoSubscriber::new()));

/// Counts the statements that sqlx says it ran, in this thread.
#[derive(Clone, Default)]
struct Statements(Arc<AtomicUsize>);

impl Subscriber for Statements {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target() == "sqlx::query"
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

struct Scene {
    api: Api,
    ana: Actor,
    panel: SiteListingUseCases,
    public: PublishedListings,
}

fn days(count: i32) -> Option<i32> {
    Some(count)
}

fn field(error: UseCaseError) -> String {
    match error {
        UseCaseError::Validation { field, .. } => field.unwrap_or_default(),
        other => panic!("{other}"),
    }
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let ana = api.person(Uuid::now_v7(), &[READ, WRITE, MANAGE, SITE]);
        Self::with(api, ana)
    }

    fn with(api: Api, ana: Actor) -> Self {
        let panel = site_listings(&api.context);
        let public = published_listings(api.pool.clone(), api.storage.clone());
        Self {
            api,
            ana,
            panel,
            public,
        }
    }

    fn account(&self) -> Uuid {
        self.ana.workspace_id()
    }

    fn body(changes: Value) -> Value {
        let mut body = json!({ "purpose": "sale_and_rent", "category": "apartment",
            "state": "GO", "city": "Goiânia", "district": "Setor Bueno", "bedrooms": 3,
            "sale_price_cents": 65_000_000, "accepts_financing": true, "rent_cents": 250_000,
            "guarantees": ["deposit"], "street": "Rua das Palmeiras Inventadas", "number": "1482",
            "private_notes": "segredo", "description": "Texto do imóvel." });
        let changes = changes.as_object().unwrap().clone();
        body.as_object_mut().unwrap().extend(changes);
        body
    }

    async fn property(&self, changes: Value) -> Uuid {
        let mut body = Self::body(changes);
        body["action_id"] = json!(Uuid::now_v7());
        let created = self.api.json(&self.ana, "POST", "/properties", body).await;
        assert_eq!(created.0, 201, "{}", created.1);
        created.1["data"]["id"].as_str().unwrap().parse().unwrap()
    }

    async fn version(&self, id: Uuid) -> i64 {
        let version = sqlx::query_scalar("SELECT version FROM properties.properties WHERE id = $1");
        version.bind(id).fetch_one(&self.api.pool).await.unwrap()
    }

    async fn change(&self, id: Uuid, changes: Value) {
        let mut body = Self::body(changes);
        body["version"] = json!(self.version(id).await);
        let uri = format!("/properties/{id}");
        let changed = self.api.json(&self.ana, "PATCH", &uri, body).await;
        assert_eq!(changed.0, 200, "{}", changed.1);
    }

    async fn status(&self, id: Uuid, status: &str) {
        let body = json!({ "version": self.version(id).await, "status": status });
        let uri = format!("/properties/{id}/status");
        let set = self.api.json(&self.ana, "PUT", &uri, body).await;
        assert_eq!(set.0, 200, "{}", set.1);
    }

    async fn run(&self, sql: &'static str, id: Uuid) {
        sqlx::query(sql)
            .bind(id)
            .execute(&self.api.pool)
            .await
            .unwrap();
    }

    /// A ready one, with its files.
    async fn photo(&self, property_id: Uuid) -> Uuid {
        let (id, file_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, \
             batch_id, batch_place, position, status, caption, content_type, sha256, size_bytes, versions_bytes, \
             version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at) \
             SELECT $1, $2, $3, $4, $1, $1, $1, 1, 1 + count(*), 'ready', 'Sala', 'image/jpeg', \
             sha256($1::text::bytea), 10, 10, '{320,640}', '{240,480}', 1, now(), now(), now() \
             FROM properties.photos WHERE property_id = $3",
        )
        .bind(id)
        .bind(self.account())
        .bind(property_id)
        .bind(file_id)
        .execute(&self.api.pool)
        .await
        .unwrap();
        for width in [320, 640] {
            let key = format!("property-photos/{file_id}/{width}.webp");
            let bytes = file_id.as_bytes().to_vec();
            let put = self
                .api
                .storage
                .put(self.account(), &key, bytes, "image/webp");
            put.await.unwrap();
        }
        id
    }

    /// `has_file`: the signed one was sent.
    async fn authorize(&self, id: Uuid, purpose: &str, (from, to): Period, has_file: bool) {
        let today = clock::business_date(clock::now());
        let day = |count: i32| today + Duration::days(count.into());
        sqlx::query(
            "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, \
             is_exclusive, starts_on, ends_on, file_name, storage_key, content_type, size_bytes, sent_at, \
             registered_by_member_id, created_at) \
             SELECT $1, $2, $3, $1, $4, 'Imobiliária Inventada', false, $5, $6, f.name, f.key, f.type, f.size, \
             f.sent_at, $1, now() FROM (SELECT 1) one LEFT JOIN (VALUES ('a.pdf', $1::text, 'application/pdf', \
             10::bigint, now())) AS f (name, key, type, size, sent_at) ON $7",
        )
        .bind(Uuid::now_v7())
        .bind(self.account())
        .bind(id)
        .bind(purpose)
        .bind(day(from.unwrap_or(-30)))
        .bind(to.map(day))
        .bind(has_file)
        .execute(&self.api.pool)
        .await
        .unwrap();
    }

    fn request(property_id: Uuid, version: i64, ids: &[Uuid]) -> SaveSiteListingRequest {
        let photos = ids.iter().map(|&photo_id| ChosenPhoto {
            photo_id,
            caption: None,
        });
        SaveSiteListingRequest {
            property_id,
            version,
            // Of now, unless the test says another one: see `try_save`.
            source_hash: String::new(),
            title: None,
            description: Some("Claro e ventilado.".into()),
            photos: photos.collect(),
            is_checked: true,
            accepts_findings: false,
            seen_photo_ids: ids.to_vec(),
            keeps_new_photos: false,
        }
    }

    async fn save(&self, request: SaveSiteListingRequest) -> ListingRowView {
        self.try_save(request).await.unwrap()
    }

    async fn try_save(
        &self,
        mut request: SaveSiteListingRequest,
    ) -> Result<ListingRowView, UseCaseError> {
        if request.source_hash.is_empty() {
            request.source_hash = self.source_hash(request.property_id).await;
        }
        self.panel.save.handle(&self.ana, request).await
    }

    async fn source_hash(&self, id: Uuid) -> String {
        let sql = format!("SELECT {SOURCE_HASH} FROM properties.properties p WHERE p.id = $1");
        let hash = sqlx::query_scalar(AssertSqlSafe(sql)).bind(id);
        hash.fetch_one(&self.api.pool).await.unwrap()
    }

    /// For sale and for rent, with one photo, and on the site when `purposes` are authorized.
    async fn listed(&self, purposes: &[&str]) -> Uuid {
        let id = self.property(json!({})).await;
        let photo = self.photo(id).await;
        for purpose in purposes {
            self.authorize(id, purpose, OWN, true).await;
        }
        self.save(Self::request(id, 0, &[photo])).await;
        id
    }

    /// As it is, after a text that changed.
    async fn check_again(&self, id: Uuid) {
        let draft = self.panel.get_draft.handle(&self.ana, id).await.unwrap();
        let draft = draft.draft;
        let photos = draft.photos.iter().filter(|photo| photo.is_chosen);
        let photos: Vec<Uuid> = photos.map(|photo| photo.photo.record().id).collect();
        self.save(Self::request(id, draft.row.version, &photos))
            .await;
    }

    /// Offered to everybody of the catalogue, with the photos that the copy has.
    async fn offer(&self, property_id: Uuid) -> Uuid {
        let sql = "INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, \
             partners_authorization_id, partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, \
             offered_at, offered_by_member_id, version) \
             VALUES (gen_random_uuid(), $1, $2, 'everyone', $2, 'signed', now(), $2, now(), $2, 1) RETURNING id";
        let offer_id = sqlx::query_scalar(sql)
            .bind(self.account())
            .bind(property_id);
        let offer_id = offer_id.fetch_one(&self.api.pool).await.unwrap();
        sqlx::query(
            "INSERT INTO properties.catalogue_offer_photos (catalogue_key, workspace_id, offer_id, property_id, photo_id) \
             SELECT gen_random_uuid(), workspace_id, $1, property_id, photo_id FROM properties.site_listing_photos \
             WHERE property_id = $2",
        )
        .bind(offer_id)
        .bind(property_id)
        .execute(&self.api.pool)
        .await
        .unwrap();
        offer_id
    }

    async fn code(&self, id: Uuid) -> i32 {
        let code =
            sqlx::query_scalar("SELECT code_number FROM properties.properties WHERE id = $1");
        code.bind(id).fetch_one(&self.api.pool).await.unwrap()
    }

    async fn found(&self, id: Uuid) -> Option<SiteListing> {
        let code = self.code(id).await;
        self.public.find(self.account(), code).await.unwrap()
    }

    /// What is open, as every public answer and the panel say it.
    async fn open(&self, id: Uuid) -> (bool, bool) {
        let found = self.found(id).await;
        let open = found.as_ref().map_or((false, false), |listing| {
            (listing.card.sale.is_some(), listing.card.rent.is_some())
        });
        let code = self.code(id).await;
        let is_out = open == (false, false);
        for (purpose, is_open) in [(PriceKind::Sale, open.0), (PriceKind::Rent, open.1)] {
            let page = self.page(purpose, |_| ()).await;
            let is_there = page.items.iter().any(|card| card.code_number == code);
            assert_eq!(is_there, is_open, "{purpose:?}");
            for card in page.items.iter().filter(|card| card.code_number == code) {
                assert_eq!((card.sale.is_some(), card.rent.is_some()), open);
            }
        }
        let addresses = self.public.addresses(self.account()).await.unwrap();
        assert_eq!(addresses.iter().all(|one| one.code_number != code), is_out);
        let key: Option<Uuid> = sqlx::query_scalar(
            "SELECT public_key FROM properties.site_listing_photos WHERE property_id = $1 LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&self.api.pool)
        .await
        .unwrap();
        if let Some(key) = key {
            assert_eq!(self.public.photo(key, 320).await.unwrap().is_none(), is_out);
        }
        let row = self.row(id).await;
        let in_panel = |kind| {
            let state = row.purposes.iter().find(|state| state.purpose == kind);
            row.is_chosen
                && row.holds.is_empty()
                && state.is_some_and(|state| state.holds.is_empty())
        };
        assert_eq!((in_panel(PriceKind::Sale), in_panel(PriceKind::Rent)), open);
        let has_hold = row.is_chosen
            && (!row.holds.is_empty() || row.purposes.iter().any(|state| !state.holds.is_empty()));
        let held = ListingRowFilter {
            is_chosen: true,
            has_hold: true,
            ..ListingRowFilter::default()
        };
        let held = self.rows(held).await;
        assert_eq!(held.iter().any(|row| row.property_id == id), has_hold);
        open
    }

    async fn page(
        &self,
        purpose: PriceKind,
        change: impl FnOnce(&mut ListingFilter),
    ) -> FoundListings {
        let mut filter = ListingFilter {
            purpose,
            category: None,
            city: None,
            district: None,
            min_price_cents: None,
            max_price_cents: None,
            min_bedrooms: None,
            min_parking_spaces: None,
            sort: ListingSort::Newest,
        };
        change(&mut filter);
        let page = PageRequest::default();
        self.public
            .page(self.account(), &filter, page)
            .await
            .unwrap()
    }

    async fn codes(&self, purpose: PriceKind, change: impl FnOnce(&mut ListingFilter)) -> Vec<i32> {
        let page = self.page(purpose, change).await;
        page.items.iter().map(|card| card.code_number).collect()
    }

    async fn rows(&self, filter: ListingRowFilter) -> Vec<ListingRow> {
        let page = PageRequest::default();
        let listed = self.panel.list.handle(&self.ana, filter, page).await;
        listed
            .unwrap()
            .data
            .into_iter()
            .map(|one| one.row)
            .collect()
    }

    async fn row(&self, id: Uuid) -> ListingRow {
        let draft = self.panel.get_draft.handle(&self.ana, id).await;
        draft.unwrap().draft.row
    }

    async fn is_kept(&self, id: Uuid) -> bool {
        let kept = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.site_listings WHERE property_id = $1) \
             OR EXISTS (SELECT 1 FROM properties.site_listing_photos WHERE property_id = $1)",
        );
        kept.bind(id).fetch_one(&self.api.pool).await.unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn each_purpose_opens_by_its_own_authorization(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let case = async |given: &[(&str, Period, bool)]| {
        let id = scene.listed(&[]).await;
        for (purpose, period, has_file) in given {
            scene.authorize(id, purpose, *period, *has_file).await;
        }
        let holds = scene.row(id).await.purposes;
        let holds = holds.iter().map(|state| state.holds.first().copied());
        (scene.open(id).await, holds.collect::<Vec<_>>())
    };
    use PurposeHold::*;
    let ended = (days(-30), days(-1));
    let last_day = (days(-30), days(0));
    let next = (days(1), None);

    assert_eq!(
        case(&[]).await,
        ((false, false), vec![Some(NoAuthorization); 2])
    );
    let sale = case(&[("sale", OWN, true)]).await;
    assert_eq!(
        sale,
        (
            (true, false),
            vec![None, Some(AuthorizationForOtherPurpose)]
        )
    );
    let rent = case(&[("rent", OWN, true)]).await;
    assert_eq!(
        rent,
        (
            (false, true),
            vec![Some(AuthorizationForOtherPurpose), None]
        )
    );
    let both = case(&[("sale_and_rent", OWN, true)]).await;
    assert_eq!(both, ((true, true), vec![None, None]));
    let one_of_each = case(&[("sale", OWN, true), ("rent", ended, true)]).await;
    assert_eq!(
        one_of_each,
        ((true, false), vec![None, Some(AuthorizationOver)])
    );
    let over = case(&[("sale_and_rent", ended, true)]).await;
    assert_eq!(over, ((false, false), vec![Some(AuthorizationOver); 2]));
    let today = case(&[("sale_and_rent", last_day, true)]).await;
    assert_eq!(today, ((true, true), vec![None, None]));
    let without_file = case(&[("sale_and_rent", OWN, false)]).await;
    assert_eq!(
        without_file,
        ((false, false), vec![Some(AuthorizationWithoutFile); 2])
    );
    let scheduled = case(&[("sale_and_rent", next, true)]).await;
    assert_eq!(
        scheduled,
        ((false, false), vec![Some(AuthorizationNotStarted); 2])
    );
    // The last to start counts, even over one that has the file.
    let replaced = case(&[("sale", OWN, true), ("sale", (days(-2), None), false)]).await;
    assert_eq!(replaced.0, (false, false));
}

#[sqlx::test(migrations = false)]
async fn each_state_of_the_property_holds_what_it_should(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale", "rent"]).await;
    assert_eq!(scene.open(id).await, (true, true));

    for (status, hold) in [
        ("sold", PropertyHold::Sold),
        ("rented", PropertyHold::Rented),
        ("off_market", PropertyHold::OffMarket),
    ] {
        scene.status(id, status).await;
        assert_eq!(scene.open(id).await, (false, false), "{status}");
        assert_eq!(scene.row(id).await.holds, [hold]);
    }
    scene.status(id, "reserved").await;
    assert_eq!(scene.open(id).await, (true, true));
    assert!(scene.found(id).await.unwrap().card.is_reserved);
    scene.status(id, "available").await;

    scene.change(id, json!({ "sale_price_cents": null })).await;
    assert_eq!(scene.open(id).await, (false, true));
    let sale = &scene.row(id).await.purposes[0];
    assert_eq!(sale.holds, [PurposeHold::NoPrice]);
    scene
        .change(id, json!({ "purpose": "sale", "accepts_loss": true }))
        .await;
    assert_eq!(scene.open(id).await, (true, false));
    assert_eq!(scene.row(id).await.purposes.len(), 1);
    scene.change(id, json!({})).await;
    assert_eq!(scene.open(id).await, (true, true));

    for closed in ["leaving_since", "transferred_at"] {
        // An individual account has none of these, and the rule does not count on it.
        let sql = match closed {
            "leaving_since" => {
                "UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = id, \
                 leaving_since = now() WHERE id = $1"
            }
            _ => "UPDATE properties.properties SET transferred_at = now() WHERE id = $1",
        };
        scene.run(sql, id).await;
        assert!(scene.found(id).await.is_none(), "{closed}");
    }
}

#[sqlx::test(migrations = false)]
async fn without_a_ready_photo_it_is_out_and_the_photo_leaves_with_it(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let listing = scene.found(id).await.unwrap();
    let key = listing.card.cover.public_key;
    assert_eq!(key.get_version_num(), 4);
    let account = scene.public.account_of_photo(key).await.unwrap();
    assert_eq!(account, Some(scene.account()));
    assert!(scene.public.photo(key, 320).await.unwrap().is_some());
    assert!(scene.public.photo(key, 321).await.unwrap().is_none());
    assert!(
        scene
            .public
            .photo(Uuid::now_v7(), 320)
            .await
            .unwrap()
            .is_none()
    );

    let photo: Uuid = sqlx::query_scalar("SELECT photo_id FROM properties.site_listing_photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    let other = scene.photo(id).await;
    let before = scene.found(id).await.unwrap().changed_at;
    assert_eq!(scene.row(id).await.new_photos, 1);
    let uri = format!("/properties/{id}/photos/{photo}");
    let removed = scene.api.call(&scene.ana, "DELETE", &uri, vec![]).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    assert_eq!(scene.open(id).await, (false, false));
    assert_eq!(scene.row(id).await.holds, [PropertyHold::NoPhoto]);
    assert!(scene.public.photo(key, 320).await.unwrap().is_none());

    scene.save(Scene::request(id, 1, &[other])).await;
    let after = scene.found(id).await.unwrap();
    assert!(after.changed_at > before);
    assert_eq!(after.published_at, listing.published_at);
}

#[sqlx::test(migrations = false)]
async fn undoing_the_removal_keeps_the_new_photos_as_new(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.property(json!({})).await;
    let photo = scene.photo(id).await;
    scene.save(Scene::request(id, 0, &[photo])).await;
    let late = scene.photo(id).await;
    for (version, keeps_new_photos, new_photos) in [(1, true, 1), (3, false, 0)] {
        let off = scene.panel.take_off.handle(&scene.ana, id, version).await;
        off.unwrap();
        let request = Scene::request(id, version + 1, &[photo]);
        let back = SaveSiteListingRequest {
            seen_photo_ids: vec![photo, late],
            keeps_new_photos,
            ..request
        };
        assert_eq!(scene.save(back).await.row.new_photos, new_photos);
    }
}

#[sqlx::test(migrations = false)]
async fn only_the_photos_that_were_seen_at_the_check_are_not_new(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.property(json!({})).await;
    let [chosen, left_out, preparing, late] = [
        scene.photo(id).await,
        scene.photo(id).await,
        scene.photo(id).await,
        scene.photo(id).await,
    ];
    let wait = "UPDATE properties.photos SET status = 'preparing', version_widths = '{}', \
                version_heights = '{}' WHERE id = $1";
    scene.run(wait, preparing).await;
    // `late` was sent while the check was open: nobody says that it was seen. The one without an image is not believed.
    let request = SaveSiteListingRequest {
        seen_photo_ids: vec![chosen, left_out, preparing],
        ..Scene::request(id, 0, &[chosen])
    };
    assert_eq!(scene.save(request).await.row.new_photos, 1);
    let ready = "UPDATE properties.photos SET status = 'ready', version_widths = '{320}', \
                 version_heights = '{240}' WHERE id = $1";
    scene.run(ready, preparing).await;
    assert_eq!(scene.row(id).await.new_photos, 2);

    let request = SaveSiteListingRequest {
        seen_photo_ids: vec![chosen, left_out, preparing, late],
        ..Scene::request(id, 1, &[chosen])
    };
    assert_eq!(scene.save(request).await.row.new_photos, 0);
}

#[sqlx::test(migrations = false)]
async fn the_photos_follow_the_order_of_the_property(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.property(json!({})).await;
    scene.authorize(id, "sale", OWN, true).await;
    let [first, outside, last] = [
        scene.photo(id).await,
        scene.photo(id).await,
        scene.photo(id).await,
    ];
    scene.save(Scene::request(id, 0, &[last, first])).await;
    let shown = async || {
        let listing = scene.found(id).await.unwrap();
        let keys = listing.photos.iter().map(|photo| photo.public_key);
        (keys.collect::<Vec<_>>(), listing.changed_at)
    };
    let before = shown().await;
    let reorder = async |ids: [Uuid; 3]| {
        let version: i64 =
            sqlx::query_scalar("SELECT photos_version FROM properties.properties WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let uri = format!("/properties/{id}/photos/order");
        let body = json!({ "version": version, "photo_ids": ids });
        let set = scene.api.json(&scene.ana, "PUT", &uri, body).await;
        assert!(set.0 < 300, "{}", set.1);
    };
    reorder([outside, first, last]).await;
    assert_eq!(shown().await, before);
    reorder([last, outside, first]).await;
    let after = shown().await;
    assert_eq!(after.0, [before.0[1], before.0[0]]);
    assert!(after.1 > before.1);
}

#[sqlx::test(migrations = false)]
async fn the_copy_follows_each_write_and_only_what_is_public_moves_its_day(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale", "rent"]).await;
    let first = scene.found(id).await.unwrap();

    for private in [
        json!({ "private_notes": "outro segredo" }),
        json!({ "street": "Outra Rua Inventada", "zip_code": "74000123", "floor": 9 }),
        json!({ "title": "Título de dentro", "condominium_name": "Edifício Inventado" }),
        json!({ "description": "Outro texto de dentro." }),
    ] {
        scene.change(id, private).await;
        assert_eq!(scene.found(id).await.unwrap(), first);
    }
    assert!(scene.row(id).await.has_changed_text);

    let price = json!({ "sale_price_cents": 60_000_000, "rent_cents": 260_000, "bedrooms": 4 });
    scene.change(id, price).await;
    let second = scene.found(id).await.unwrap();
    assert!(second.changed_at > first.changed_at);
    assert_eq!(second.card.sale.unwrap().price_cents, 60_000_000);
    assert_eq!(second.card.rent.unwrap().rent_cents, 260_000);
    assert_eq!(second.card.title, "Apartamento de 4 quartos, Setor Bueno");
    assert_eq!(second.description.as_deref(), Some("Claro e ventilado."));
}

#[sqlx::test(migrations = false)]
async fn a_public_text_that_changes_has_to_be_checked_again(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale", "rent"]).await;
    let photo = scene.panel.get_draft.handle(&scene.ana, id).await.unwrap();
    let photo = photo.draft.photos[0].photo.record().id;

    let mut unchecked = Scene::request(id, 1, &[photo]);
    unchecked.description = Some("Outro texto do site.".into());
    unchecked.is_checked = false;
    let refused = scene.panel.save.handle(&scene.ana, unchecked).await;
    assert_eq!(field(refused.unwrap_err()), "is_checked");
    let shown = scene.found(id).await.unwrap();
    assert_eq!(shown.description.as_deref(), Some("Claro e ventilado."));

    scene.change(id, json!({ "bedrooms": 4 })).await;
    assert_eq!(scene.open(id).await, (true, true));
    assert_eq!(scene.row(id).await.version, 1);

    for (version, place) in [
        (2, json!({ "district": "Rua Inventada, 12" })),
        (4, json!({ "city": "Outra Cidade" })),
        (6, json!({ "city": "Outra Cidade", "state": "SP" })),
    ] {
        scene.change(id, place).await;
        assert_eq!(scene.open(id).await, (false, false));
        let row = scene.row(id).await;
        assert_eq!(row.holds, [PropertyHold::NotChecked]);
        assert_eq!((row.is_chosen, row.version), (true, version));

        let open_before = Scene::request(id, version - 1, &[photo]);
        let old = scene.panel.save.handle(&scene.ana, open_before).await;
        assert!(matches!(old, Err(UseCaseError::Conflict(_))));
        scene.save(Scene::request(id, version, &[photo])).await;
        assert_eq!(scene.open(id).await, (true, true));
    }
}

#[sqlx::test(migrations = false)]
async fn a_check_that_was_open_does_not_accept_a_property_that_changed(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for is_there in [false, true] {
        for change in [
            json!({ "district": "Setor Inventado" }),
            json!({ "city": "Anápolis" }),
            json!({ "state": "SP" }),
            json!({ "description": "Texto corrigido do imóvel." }),
        ] {
            let id = scene.property(json!({})).await;
            let photo = scene.photo(id).await;
            if is_there {
                scene.save(Scene::request(id, 0, &[photo])).await;
            }
            let read = scene.panel.get_draft.handle(&scene.ana, id).await.unwrap();
            let same = json!({ "sale_price_cents": 70_000_000, "private_notes": "outro segredo" });
            scene.change(id, same).await;
            assert_eq!(scene.source_hash(id).await, read.draft.source_hash);

            scene.change(id, change.clone()).await;
            let kept = scene.row(id).await.has_changed_text;
            let request = |source_hash, version| SaveSiteListingRequest {
                source_hash,
                ..Scene::request(id, version, &[photo])
            };
            let version = scene.row(id).await.version;
            let old = request(read.draft.source_hash, version);
            let old = scene.try_save(old).await.err();
            assert!(
                matches!(old, Some(UseCaseError::Conflict(_))),
                "{is_there} {change}"
            );
            assert_eq!(scene.is_kept(id).await, is_there);
            assert_eq!(scene.row(id).await.has_changed_text, kept);
            let new = request(scene.source_hash(id).await, version);
            assert!(scene.save(new).await.row.is_chosen);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn only_a_place_that_really_changed_takes_out_what_was_on_the_site(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale", "rent"]).await;
    for same in [
        json!({}),
        json!({ "district": " Setor Bueno ", "city": "Goiânia" }),
        json!({ "sale_price_cents": 70_000_000, "rent_cents": 300_000 }),
        json!({ "private_area": "88.5", "bedrooms": 4, "suites": 1 }),
        json!({ "category": "house" }),
        json!({ "title": "Título de dentro", "description": "Outro texto de dentro." }),
        json!({ "street": "Outra Rua Inventada", "number": "7" }),
    ] {
        scene.change(id, same.clone()).await;
        assert_eq!(scene.open(id).await, (true, true), "{same}");
        assert_eq!(scene.row(id).await.version, 1, "{same}");
    }

    let taken_off = scene.listed(&["sale"]).await;
    let off = scene.panel.take_off.handle(&scene.ana, taken_off, 1).await;
    off.unwrap();
    scene.change(taken_off, json!({ "city": "Anápolis" })).await;
    let counts = scene.panel.count.handle(&scene.ana).await.unwrap();
    assert_eq!((counts.chosen, counts.waiting_check), (1, 0));
    let never = scene.property(json!({})).await;
    scene.change(never, json!({ "city": "Anápolis" })).await;
    assert_eq!(scene.row(never).await.version, 0);
}

#[sqlx::test(migrations = false)]
async fn who_waits_for_a_check_comes_first_and_the_property_says_who_checks(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let assistant = scene.api.person(scene.account(), &[READ, WRITE]);
    let members = &scene.api.members;
    for member in members.list_active(scene.account()).await.unwrap() {
        if member.user_id == scene.ana.user_id() {
            members.allow(member.id, &[SITE]);
        }
    }
    let first = scene.listed(&["sale"]).await;
    let second = scene.listed(&["sale"]).await;
    let site = async |who: &Actor, id: Uuid| {
        let uri = format!("/properties/{id}");
        scene.api.json(who, "GET", &uri, json!({})).await.1["data"]["site"].clone()
    };
    let expected = |is_checked, can_check| json!({ "is_checked": is_checked, "can_check": can_check, "checkers": ["Pessoa Inventada"] });
    assert_eq!(site(&scene.ana, first).await, expected(true, true));
    assert_eq!(site(&assistant, first).await, expected(true, false));

    let mut body = Scene::body(json!({ "district": "Setor Inventado" }));
    body["version"] = json!(scene.version(first).await);
    let uri = format!("/properties/{first}");
    let saved = scene.api.json(&assistant, "PATCH", &uri, body).await;
    assert_eq!(saved.1["data"]["site"], expected(false, false));

    let chosen = || ListingRowFilter {
        is_chosen: true,
        ..ListingRowFilter::default()
    };
    let ids = async || -> Vec<Uuid> {
        let rows = scene.rows(chosen()).await;
        rows.iter().map(|row| row.property_id).collect()
    };
    assert_eq!(ids().await, [first, second]);
    let counts = scene.panel.count.handle(&scene.ana).await.unwrap();
    assert_eq!(
        (counts.waiting_check, counts.with_hold, counts.shown),
        (1, 2, 1)
    );
    scene.check_again(first).await;
    assert_eq!(ids().await, [second, first]);

    let off = scene.panel.take_off.handle(&scene.ana, first, 3).await;
    off.unwrap();
    assert_eq!(site(&scene.ana, first).await, Value::Null);
}

#[sqlx::test(migrations = false)]
async fn every_column_of_the_property_was_decided(pool: PgPool) {
    crate::test_support::migrated(&pool).await;
    let columns = |table: &'static str| {
        let columns = sqlx::query_scalar::<_, String>(
            "SELECT column_name::text FROM information_schema.columns \
             WHERE table_schema = 'properties' AND table_name = $1",
        );
        let pool = pool.clone();
        async move { columns.bind(table).fetch_all(&pool).await.unwrap() }
    };
    let of_property: BTreeSet<String> = columns("properties").await.into_iter().collect();
    let decided = PUBLIC.iter().chain(&PRIVATE).map(|name| name.to_string());
    assert_eq!(of_property, decided.collect());
    assert_eq!(of_property.len(), PUBLIC.len() + PRIVATE.len());

    let own = "property_id workspace_id title description highlight_position is_chosen is_checked checked_at \
        checked_by_member_id seen_photo_ids source_text_hash published_at changed_at version";
    let of_listing: BTreeSet<String> = columns("site_listings").await.into_iter().collect();
    let expected = PUBLIC.into_iter().chain(own.split_whitespace());
    assert_eq!(of_listing, expected.map(String::from).collect());
}

/// A template keeps only the key, and what it says is decided at each reading.
#[sqlx::test(migrations = false)]
async fn a_photo_kept_by_its_key_appears_only_while_its_property_does(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let key = scene.found(id).await.unwrap().photos[0].public_key;
    let keyed = async |account: Uuid| {
        let keys = [key, Uuid::new_v4()];
        scene.public.keyed_photos(account, &keys).await.unwrap()
    };
    let shown = keyed(scene.account()).await;
    assert_eq!(shown.len(), 1);
    assert_eq!(
        (shown[0].public_key, shown[0].code_number),
        (key, scene.code(id).await)
    );
    let photo = shown[0].shown.clone().unwrap().photo;
    assert_eq!(photo, scene.found(id).await.unwrap().photos[0]);
    assert!(keyed(Uuid::now_v7()).await.is_empty());

    scene.status(id, "off_market").await;
    let held = keyed(scene.account()).await;
    assert_eq!((held.len(), held[0].shown.is_none()), (1, true));
    assert_eq!(held[0].code_number, shown[0].code_number);
    scene.status(id, "available").await;
    assert!(keyed(scene.account()).await[0].shown.is_some());

    let uri = format!("/properties/{id}?version={}", scene.version(id).await);
    let removed = scene.api.call(&scene.ana, "DELETE", &uri, vec![]).await;
    assert!(removed.0 < 300, "{}", removed.1);
    assert!(keyed(scene.account()).await.is_empty());
}

/// Not checked, it is out for a while. Taken off, its old addresses never open again, and so neither does the key in a template.
#[sqlx::test(migrations = false)]
async fn a_photo_comes_back_after_a_check_and_not_after_leaving_the_site(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let first = scene.found(id).await.unwrap().photos[0].public_key;
    let keyed = async |key: Uuid| {
        let photos = scene.public.keyed_photos(scene.account(), &[key]).await;
        let photos = photos.unwrap();
        photos.first().map(|photo| photo.shown.is_some())
    };
    scene.change(id, json!({ "city": "Outra Cidade" })).await;
    assert_eq!(keyed(first).await, Some(false));
    scene.check_again(id).await;
    assert_eq!(keyed(first).await, Some(true));

    let photo: Uuid = sqlx::query_scalar("SELECT photo_id FROM properties.site_listing_photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    let version = scene.row(id).await.version;
    let off = scene.panel.take_off.handle(&scene.ana, id, version).await;
    let off = off.unwrap().row.version;
    assert_eq!(keyed(first).await, Some(false));
    scene.save(Scene::request(id, off, &[photo])).await;
    let second = scene.found(id).await.unwrap().photos[0].public_key;
    assert_ne!(second, first);
    assert_eq!(
        (keyed(first).await, keyed(second).await),
        (None, Some(true))
    );
}

#[sqlx::test(migrations = false)]
async fn a_removed_property_does_not_come_back_alone(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let uri = format!("/properties/{id}?version={}", scene.version(id).await);
    let removed = scene.api.call(&scene.ana, "DELETE", &uri, vec![]).await;
    assert!(removed.0 < 300, "{}", removed.1);
    assert!(!scene.is_kept(id).await);
    assert!(scene.found(id).await.is_none());
    let uri = format!("/properties/{id}/restoration");
    let restored = scene.api.call(&scene.ana, "POST", &uri, vec![]).await;
    assert!(restored.0 < 300, "{}", restored.1);
    assert_eq!(scene.open(id).await, (false, false));
    assert_eq!(scene.row(id).await.version, 0);
}

#[sqlx::test(migrations = false)]
async fn it_is_erased_with_its_only_owner_and_goes_on_with_another(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let [alone, shared] = [scene.listed(&["sale"]).await, scene.listed(&["sale"]).await];
    let [rui, lia] = [Uuid::now_v7(), Uuid::now_v7()];
    for (property, contact) in [(alone, rui), (shared, rui), (shared, lia)] {
        sqlx::query("INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
             VALUES ($1, $2, $3, $3, now())")
            .bind(scene.account())
            .bind(property)
            .bind(contact)
            .execute(&pool)
            .await
            .unwrap();
    }
    let mut tx = pool.begin().await.unwrap();
    erase_owner(&mut tx, scene.account(), rui, clock::now())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(!scene.is_kept(alone).await);
    assert!(scene.found(alone).await.is_none());
    assert_eq!(scene.open(shared).await, (true, false));
}

#[sqlx::test(migrations = false)]
async fn the_lists_filter_count_and_order_by_purpose(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let first = scene.listed(&["sale", "rent"]).await;
    let second = scene.listed(&["rent"]).await;
    scene
        .change(
            second,
            json!({ "rent_cents": 200_000, "bedrooms": 1, "category": "house",
            "private_area": "90", "district": "setor BUENO" }),
        )
        .await;
    scene.check_again(second).await;
    scene.change(first, json!({ "private_area": "120" })).await;
    let third = scene.listed(&["sale"]).await;
    scene
        .change(
            third,
            json!({ "sale_price_cents": 90_000_000, "city": "Anápolis",
            "district": "Centro", "parking_spaces": 2 }),
        )
        .await;
    scene.check_again(third).await;
    let [one, two, three] = [first, second, third].map(|id| scene.code(id));
    let (one, two, three) = (one.await, two.await, three.await);
    use PriceKind::{Rent, Sale};

    let counts = scene.public.counts(scene.account()).await.unwrap();
    assert_eq!((counts.total, counts.for_sale, counts.for_rent), (3, 2, 2));
    assert_eq!(scene.codes(Sale, |_| ()).await, [three, one]);
    assert_eq!(scene.codes(Rent, |_| ()).await, [two, one]);
    let sorted = |sort| move |filter: &mut ListingFilter| filter.sort = sort;
    assert_eq!(
        scene.codes(Sale, sorted(ListingSort::PriceAsc)).await,
        [one, three]
    );
    assert_eq!(
        scene.codes(Rent, sorted(ListingSort::PriceDesc)).await,
        [one, two]
    );
    let by_area = |category| {
        move |filter: &mut ListingFilter| {
            (filter.sort, filter.category) = (ListingSort::AreaDesc, category);
        }
    };
    assert_eq!(
        scene.codes(Sale, by_area(Some(Category::Apartment))).await,
        [one, three]
    );
    assert_eq!(scene.codes(Sale, by_area(None)).await, [three, one]);
    let min = |filter: &mut ListingFilter| filter.min_price_cents = Some(70_000_000);
    assert_eq!(scene.codes(Sale, min).await, [three]);
    let max = |filter: &mut ListingFilter| filter.max_price_cents = Some(200_000);
    assert_eq!(scene.codes(Rent, max).await, [two]);
    let district = |filter: &mut ListingFilter| filter.district = Some("Setor Bueno".into());
    assert_eq!(scene.codes(Rent, district).await, [two, one]);
    let bedrooms = |filter: &mut ListingFilter| filter.min_bedrooms = Some(2);
    assert_eq!(scene.codes(Rent, bedrooms).await, [one]);
    let spaces = |filter: &mut ListingFilter| filter.min_parking_spaces = Some(1);
    assert_eq!(scene.codes(Sale, spaces).await, [three]);

    let page = scene
        .page(Rent, |filter| filter.category = Some(Category::House))
        .await;
    assert_eq!((page.total, page.items.len()), (1, 1));
    let facets = page.facets;
    assert_eq!(
        facets.categories,
        [(Category::Apartment, 1), (Category::House, 1)]
    );
    assert_eq!(facets.cities.len(), 1);
    assert_eq!((facets.districts.len(), facets.districts[0].count), (1, 2));

    let similar = |code| scene.public.similar(scene.account(), code, 3);
    let codes = |cards: Vec<ListingCard>| {
        cards
            .iter()
            .map(|card| card.code_number)
            .collect::<Vec<_>>()
    };
    assert_eq!(codes(similar(one).await.unwrap()), [two]);
    assert!(codes(similar(three).await.unwrap()).is_empty());
}

#[sqlx::test(migrations = false)]
async fn what_is_saved_was_checked(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let door = json!({ "condominium_name": "Residencial das Flores Inventadas", "block": "B", "unit": "1203" });
    let id = scene.property(door).await;
    let photo = scene.photo(id).await;
    let other = scene.property(json!({})).await;
    let foreign = scene.photo(other).await;
    let refused = async |change: fn(&mut SaveSiteListingRequest, Uuid)| {
        let mut request = Scene::request(id, 0, &[photo]);
        change(&mut request, foreign);
        field(scene.try_save(request).await.unwrap_err())
    };
    assert_eq!(
        refused(|request, _| request.is_checked = false).await,
        "is_checked"
    );
    let of_another = refused(|request, foreign| request.photos[0].photo_id = foreign);
    assert_eq!(of_another.await, "photos");
    let twice = refused(|request, _| request.photos.push(request.photos[0].clone()));
    assert_eq!(twice.await, "photos");
    let phone = refused(|request, _| request.title = Some("Ligue (62) 99999-0000".into()));
    assert_eq!(phone.await, "accepts_findings");
    let street = "Vista da Rua das Palmeiras Inventadas";
    let caption = refused(|request, _| {
        request.photos[0].caption = Some("Vista da Rua das Palmeiras Inventadas".into())
    });
    assert_eq!(caption.await, "accepts_findings");
    for text in [
        "No Residencial das Flores Inventadas",
        "Fica no bloco B",
        "Apto 1203",
    ] {
        let mut request = Scene::request(id, 0, &[photo]);
        request.description = Some(text.into());
        let refused = scene.try_save(request).await.err().unwrap();
        assert_eq!(field(refused), "accepts_findings", "{text}");
    }
    let mut request = Scene::request(id, 0, &[photo]);
    request.title = Some("Ligue (62) 99999-0000".into());
    request.description = Some("Ou 62 3222-0000, por R$ 650.000.".into());
    request.photos[0].caption = Some("(62) 99999-0000".into());
    let found = scene.panel.save.handle(&scene.ana, request).await;
    assert_eq!(
        found.unwrap_err().body().error.message,
        "Os textos parecem ter: telefone “(62) 99999-0000”, “62 3222-0000”; valor em R$ “R$ 650.000”. \
         Confira antes de salvar."
    );
    assert!(!scene.is_kept(id).await);

    let mut request = Scene::request(id, 0, &[photo]);
    request.photos[0].caption = Some(street.into());
    request.accepts_findings = true;
    assert_eq!(scene.save(request).await.row.version, 1);
    let draft = scene.panel.get_draft.handle(&scene.ana, id).await.unwrap();
    assert_eq!(draft.draft.photos[0].caption.as_deref(), Some(street));
    assert_eq!(draft.images[0].len(), 2);
    let old = scene
        .panel
        .save
        .handle(&scene.ana, Scene::request(id, 0, &[]))
        .await;
    assert!(matches!(old, Err(UseCaseError::Conflict(_))));
    let written: String = sqlx::query_scalar(
        "SELECT string_agg(payload::text, ' ') FROM kernel.outbox WHERE payload::text LIKE '%site_listing%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!written.contains("Palmeiras") && !written.contains("ventilado"));

    scene.rows(ListingRowFilter::default()).await;
    scene.panel.count.handle(&scene.ana).await.unwrap();
    let opened: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload::text LIKE '%site_listing%' \
         AND payload::text LIKE '%consulted%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(opened.len(), 1, "only the opening of the check, once");
    let opened = opened[0].as_object().unwrap();
    assert_eq!(opened["changes"], json!({}));
    let names: Vec<&str> = opened.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "action",
            "actor_id",
            "changes",
            "channel",
            "entity",
            "entity_id"
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn taken_off_it_keeps_the_texts_and_loses_the_addresses_of_its_photos(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let photo: Uuid = sqlx::query_scalar("SELECT photo_id FROM properties.site_listing_photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    let key = async || scene.found(id).await.unwrap().card.cover.public_key;
    let first = key().await;
    let mut request = Scene::request(id, 1, &[photo]);
    request.title = Some("Apartamento claro".into());
    scene.save(request).await;
    assert_eq!(key().await, first);

    scene
        .panel
        .highlight
        .handle(&scene.ana, &[id])
        .await
        .unwrap();
    let off = scene
        .panel
        .take_off
        .handle(&scene.ana, id, 2)
        .await
        .unwrap();
    assert_eq!(
        (off.row.is_chosen, off.row.highlight_position),
        (false, None)
    );
    assert_eq!(off.row.holds, [PropertyHold::NotChecked]);
    assert_eq!(scene.open(id).await, (false, false));
    let draft = scene
        .panel
        .get_draft
        .handle(&scene.ana, id)
        .await
        .unwrap()
        .draft;
    assert_eq!(draft.title.as_deref(), Some("Apartamento claro"));
    assert_eq!(draft.description.as_deref(), Some("Claro e ventilado."));

    scene.save(Scene::request(id, 3, &[photo])).await;
    assert_ne!(key().await, first);
    assert!(scene.public.photo(first, 320).await.unwrap().is_none());
}

/// A copy that only the catalogue shows, which has no gate of its own for a text that nobody checked.
#[sqlx::test(migrations = false)]
async fn a_copy_off_the_site_loses_the_check_with_a_new_place_too(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let off = scene.panel.take_off.handle(&scene.ana, id, 1).await;
    off.unwrap();
    let copy = async || -> (bool, bool, i64) {
        sqlx::query_as("SELECT is_chosen, is_checked, version FROM properties.site_listings")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    scene.change(id, json!({ "bedrooms": 4 })).await;
    assert_eq!(copy().await, (false, true, 2));
    let place = json!({ "district": "Rua Inventada, 12" });
    scene.change(id, place).await;
    assert_eq!(copy().await, (false, false, 3));
}

#[sqlx::test(migrations = false)]
async fn a_copy_written_without_the_site_is_not_on_it(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let photo: Uuid = sqlx::query_scalar("SELECT photo_id FROM properties.site_listing_photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    let first = scene.found(id).await.unwrap().card.cover.public_key;
    let write = async |version: i64, is_on_site: bool| {
        let change = SiteListingChange {
            property_id: id,
            version,
            source_hash: scene.source_hash(id).await,
            title: Some("Só no catálogo".into()),
            description: None,
            photos: vec![ChosenPhoto {
                photo_id: photo,
                caption: None,
            }],
            seen_photo_ids: vec![photo],
            keeps_new_photos: false,
            member_id: Uuid::now_v7(),
        };
        let mut tx = pool.begin().await.unwrap();
        write_copy(&mut tx, scene.account(), &change, is_on_site, true)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    };
    let copy = async || -> (bool, bool, Option<String>, Uuid) {
        sqlx::query_as(
            "SELECT l.is_chosen, l.is_checked, l.title, sp.public_key FROM properties.site_listings l \
             JOIN properties.site_listing_photos sp ON sp.property_id = l.property_id",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    for version in [1, 2] {
        write(version, false).await;
        let title = Some("Só no catálogo".to_string());
        assert_eq!(copy().await, (false, true, title, first));
        assert_eq!(scene.open(id).await, (false, false));
        assert!(scene.public.photo(first, 320).await.unwrap().is_none());
    }
    write(3, true).await;
    assert_eq!(scene.open(id).await, (true, false));
    assert!(scene.public.photo(first, 320).await.unwrap().is_some());
}

#[sqlx::test(migrations = false)]
async fn up_to_six_are_highlighted_in_order(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let mut ids = Vec::new();
    for _ in 0..7 {
        ids.push(scene.listed(&["sale"]).await);
    }
    let highlights = async || {
        let (are_chosen, items) = scene.public.highlights(scene.account()).await.unwrap();
        let ids: Vec<Uuid> = items.iter().map(|card| card.property_id).collect();
        (are_chosen, ids)
    };
    let highlight = async |ids: &[Uuid]| scene.panel.highlight.handle(&scene.ana, ids).await;
    let newest: Vec<Uuid> = ids.iter().rev().take(6).copied().collect();
    assert_eq!(highlights().await, (false, newest));

    highlight(&ids[..6]).await.unwrap();
    assert_eq!(highlights().await, (true, ids[..6].to_vec()));
    let changed = [ids[6], ids[0], ids[5]];
    highlight(&changed).await.unwrap();
    assert_eq!(highlights().await, (true, changed.to_vec()));
    scene.status(ids[0], "sold").await;
    assert_eq!(highlights().await, (true, vec![ids[6], ids[5]]));

    assert_eq!(field(highlight(&ids).await.unwrap_err()), "property_ids");
    let twice = highlight(&[ids[1], ids[1]]).await;
    assert_eq!(field(twice.unwrap_err()), "property_ids");
    let never_chosen = scene.property(json!({})).await;
    let outside = highlight(&[never_chosen]).await;
    assert_eq!(field(outside.unwrap_err()), "property_ids");
}

#[sqlx::test(migrations = false)]
async fn the_panel_lists_what_may_be_chosen_and_counts_what_is_there(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let shown = scene.listed(&["sale"]).await;
    let held = scene.listed(&[]).await;
    let ready = scene
        .property(json!({ "title": "Cobertura com vista" }))
        .await;
    scene.photo(ready).await;
    scene.authorize(ready, "sale", OWN, true).await;
    let without_photo = scene.property(json!({})).await;

    let counts = scene.panel.count.handle(&scene.ana).await.unwrap();
    let expected = ListingCounts {
        chosen: 2,
        shown: 1,
        shown_for_sale: 1,
        shown_for_rent: 0,
        with_hold: 2,
        waiting_check: 0,
    };
    assert_eq!(counts, expected);
    let list = async |filter: ListingRowFilter| {
        let rows = scene.rows(filter).await;
        rows.iter().map(|row| row.property_id).collect::<Vec<_>>()
    };
    let default = ListingRowFilter::default;
    let chosen = || ListingRowFilter {
        is_chosen: true,
        ..default()
    };
    assert_eq!(list(chosen()).await, [shown, held]);
    assert_eq!(list(default()).await, [ready, without_photo]);
    let only_ready = ListingRowFilter {
        only_ready: true,
        ..default()
    };
    assert_eq!(list(only_ready).await, [ready]);
    let search = |text: &str| ListingRowFilter {
        search: Some(text.into()),
        ..default()
    };
    assert_eq!(list(search("cobertura COM")).await, [ready]);
    let code = format!("im-{:04}", scene.code(without_photo).await);
    assert_eq!(list(search(&code)).await, [without_photo]);
    assert!(list(search("inexistente")).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn two_hundred_is_the_limit_of_an_account(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    for _ in 0..199 {
        let more = scene.property(json!({})).await;
        sqlx::query(
            "INSERT INTO properties.site_listings SELECT (jsonb_populate_record(l, jsonb_build_object( \
             'property_id', p.id, 'code_number', p.code_number))).* \
             FROM properties.site_listings l CROSS JOIN properties.properties p \
             WHERE l.property_id = $1 AND p.id = $2",
        )
        .bind(id)
        .bind(more)
        .execute(&pool)
        .await
        .unwrap();
    }
    let another = scene.property(json!({})).await;
    let full = scene
        .panel
        .save
        .handle(&scene.ana, Scene::request(another, 0, &[]))
        .await;
    assert!(matches!(full, Err(UseCaseError::Refused(message)) if message == FULL));
    scene.save(Scene::request(id, 1, &[])).await;
    scene
        .panel
        .take_off
        .handle(&scene.ana, id, 2)
        .await
        .unwrap();
    scene.save(Scene::request(another, 0, &[])).await;
}

#[sqlx::test(migrations = false)]
async fn an_account_never_reaches_the_other_and_an_agency_has_no_site(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let code = scene.code(id).await;
    let account = Uuid::now_v7();
    let bia = scene.api.person(account, &[READ, WRITE, MANAGE, SITE]);

    let public = &scene.public;
    assert!(public.find(account, code).await.unwrap().is_none());
    assert_eq!(
        public.counts(account).await.unwrap(),
        ShownCounts::default()
    );
    assert!(public.addresses(account).await.unwrap().is_empty());
    assert!(public.highlights(account).await.unwrap().1.is_empty());
    assert!(public.similar(account, code, 3).await.unwrap().is_empty());
    let panel = &scene.panel;
    let of_another = [
        panel
            .save
            .handle(&bia, Scene::request(id, 1, &[]))
            .await
            .err(),
        panel.take_off.handle(&bia, id, 1).await.err(),
        panel.get_draft.handle(&bia, id).await.err(),
    ];
    for error in of_another {
        assert!(matches!(error, Some(UseCaseError::NotFound(_))));
    }
    let highlighted = panel.highlight.handle(&bia, &[id]).await;
    assert_eq!(field(highlighted.unwrap_err()), "property_ids");
    assert_eq!(scene.open(id).await, (true, false));

    let reader = scene.api.person(scene.account(), &[READ, WRITE, MANAGE]);
    let refused = panel.count.handle(&reader).await;
    assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    let agency = scene.ana.clone().in_agency(Uuid::now_v7());
    let hidden = panel.count.handle(&agency).await;
    assert!(matches!(hidden, Err(UseCaseError::NotFound(_))));
}

#[sqlx::test(migrations = false)]
async fn a_photo_that_does_not_exist_costs_the_same_statements(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let shown = scene.listed(&["sale"]).await;
    let key = scene.found(shown).await.unwrap().card.cover.public_key;
    let held = scene.listed(&[]).await;
    let held_key: Uuid = sqlx::query_scalar(
        "SELECT public_key FROM properties.site_listing_photos WHERE property_id = $1",
    )
    .bind(held)
    .fetch_one(&pool)
    .await
    .unwrap();
    let public = &scene.public;
    LazyLock::force(&SECOND_DISPATCH);
    let statements = async |key: Uuid| {
        let counted = Statements::default();
        let guard = tracing::subscriber::set_default(counted.clone());
        let account = public.account_of_photo(key).await.unwrap();
        let of_account = counted.0.load(Ordering::Relaxed);
        public.photo(key, 320).await.unwrap();
        drop(guard);
        (account, of_account, counted.0.load(Ordering::Relaxed))
    };
    let account = Some(scene.account());
    assert_eq!(statements(key).await, (account, 1, 2));
    assert_eq!(statements(held_key).await, (account, 1, 2));
    assert_eq!(statements(Uuid::nil()).await, (None, 1, 2));
    assert_eq!(statements(Uuid::now_v7()).await, (None, 1, 2));
}

/// By the property that is removed, and by the only owner who is anonymized. The offer of another one stays.
#[sqlx::test(migrations = false)]
async fn an_erased_copy_closes_its_offer_and_says_so(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let mut offers = Vec::new();
    for _ in 0..3 {
        let id = scene.listed(&["sale"]).await;
        offers.push((id, scene.offer(id).await));
    }
    let [removed, anonymized, kept] = offers.try_into().unwrap();
    let uri = format!(
        "/properties/{}?version={}",
        removed.0,
        scene.version(removed.0).await
    );
    let answer = scene.api.call(&scene.ana, "DELETE", &uri, vec![]).await;
    assert!(answer.0 < 300, "{}", answer.1);
    let owner = Uuid::now_v7();
    sqlx::query("INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
         VALUES ($1, $2, $3, $3, now())")
        .bind(scene.account())
        .bind(anonymized.0)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    erase_owner(&mut tx, scene.account(), owner, clock::now())
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let left: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM properties.catalogue_offers")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, [kept.1]);
    let told: Vec<(Uuid, Value)> = sqlx::query_as(
        "SELECT workspace_id, payload FROM kernel.outbox WHERE event_type = 'property.offer_closed' \
         ORDER BY occurred_at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let closed = |offer_id: Uuid| (scene.account(), json!({ "offer_id": offer_id }));
    assert_eq!(told, [closed(removed.1), closed(anonymized.1)]);
}

/// The photos would leave the catalogue by a save that is only of the site.
#[sqlx::test(migrations = false)]
async fn a_property_only_in_the_catalogue_goes_to_the_site_with_the_same_photos(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.listed(&["sale"]).await;
    let off = scene.panel.take_off.handle(&scene.ana, id, 1).await;
    off.unwrap();
    scene.offer(id).await;
    let photos = async || -> Vec<(Uuid, Uuid, Uuid)> {
        sqlx::query_as(
            "SELECT sp.photo_id, sp.public_key, op.catalogue_key FROM properties.site_listing_photos sp \
             JOIN properties.catalogue_offer_photos op USING (photo_id) JOIN properties.photos ph ON ph.id = sp.photo_id \
             ORDER BY ph.position",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = photos().await;
    let first = before[0].0;
    let second = scene.photo(id).await;

    scene.save(Scene::request(id, 2, &[first, second])).await;
    let after = photos().await;
    assert_eq!((after.len(), after[0]), (2, before[0]));
    assert_eq!(after[1].0, second);
    scene.save(Scene::request(id, 3, &[second])).await;
    assert_eq!(photos().await, [after[1]]);
}
