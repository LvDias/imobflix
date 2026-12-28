use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use shared_kernel::Storage;
use time::Duration;
use time::macros::datetime;

use super::super::postgres_catalogue_desk_repository::access_number;
use super::super::site_listing_copy::{PRIVATE, PUBLIC};
use super::*;
use crate::infra::http::photo::tests::Api;

/// What each offer of a range is made of: the property, its photo, its authorization and the offer have the number as id.
const SCENE: &str = "\
    CREATE FUNCTION pg_temp.id(n bigint) RETURNS uuid LANGUAGE sql AS \
      $$ SELECT lpad(to_hex(n), 32, '0')::uuid $$; \
    INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, \
      category, status, title, title_is_manual, guarantees, rent_cents, state, city, district, reference_points, street, \
      street_number, complement, block, unit, floor, condominium_name, zip_code, description, private_notes, version, \
      created_at, updated_at) \
      SELECT pg_temp.id(n), :a, pg_temp.id(n), n, pg_temp.id(n), 'sale_and_rent', 'house', 'available', 'MARCA titulo', \
      true, '{deposit}', 987654, 'GO', :c, 'Bairro ' || n % 3, '{MARCA perto}', 'MARCA rua', 'MARCA numero', \
      'MARCA complemento', 'MARCA bloco', 'MARCA unidade', 7, 'MARCA condominio', 'MARCA cep', 'MARCA texto', \
      'MARCA notas', 1, now(), now() FROM generate_series(:from, :to) n; \
    INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, batch_id, \
      batch_place, position, status, caption, content_type, sha256, size_bytes, versions_bytes, version_widths, \
      version_heights, attempts, next_attempt_at, created_at, updated_at) \
      SELECT pg_temp.id(n), :a, pg_temp.id(n), pg_temp.id(n), pg_temp.id(n), pg_temp.id(n), pg_temp.id(n), 1, 1, \
      'ready', 'MARCA legenda', 'image/jpeg', sha256(n::text::bytea), 10, 10, '{320,1024,1600}', '{240,768,1200}', 1, \
      now(), now(), now() FROM generate_series(:from, :to) n; \
    INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, \
      starts_on, file_name, storage_key, content_type, size_bytes, sent_at, registered_by_member_id, created_at) \
      SELECT pg_temp.id(n), :a, pg_temp.id(n), pg_temp.id(n), 'sale', 'MARCA dada a', false, :today::date - 30, \
      'MARCA arquivo', 'signed/' || n, 'application/pdf', 10, now(), pg_temp.id(n), now() \
      FROM generate_series(:from, :to) n; \
    INSERT INTO properties.site_listings (property_id, workspace_id, code_number, title, description, is_chosen, \
      is_checked, checked_at, checked_by_member_id, seen_photo_ids, source_text_hash, category, sale_price_cents, \
      rent_cents, guarantees, private_area, bedrooms, parking_spaces, state, city, district, published_at, changed_at, version) \
      SELECT pg_temp.id(n), :a, n, 'Casa ' || n, 'Clara e ventilada.', false, true, now(), pg_temp.id(n), '{}', \
      sha256('x'), 'house', n * 1000, 987654, '{deposit}', 1000 - n, n % 5, n % 3, 'GO', :c, 'Bairro ' || n % 3, now(), now(), 1 \
      FROM generate_series(:from, :to) n; \
    INSERT INTO properties.site_listing_photos (public_key, workspace_id, property_id, photo_id, caption) \
      SELECT pg_temp.id(n), :a, pg_temp.id(n), pg_temp.id(n), 'Sala' FROM generate_series(:from, :to) n; \
    INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, partners_authorization_id, \
      partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, offered_at, offered_by_member_id, \
      version) SELECT pg_temp.id(n), :a, pg_temp.id(n), 'everyone', pg_temp.id(n), 'signed/' || n, now(), \
      pg_temp.id(n), now() - n * interval '1 minute', pg_temp.id(n), 1 FROM generate_series(:from, :to) n; \
    INSERT INTO properties.catalogue_offer_photos (catalogue_key, workspace_id, offer_id, property_id, photo_id) \
      SELECT pg_temp.id(n + 1000000), :a, pg_temp.id(n), pg_temp.id(n), pg_temp.id(n) \
      FROM generate_series(:from, :to) n; \
    DROP FUNCTION pg_temp.id(bigint);";

fn today() -> Date {
    clock::business_date(clock::now())
}

fn id(number: u128) -> Uuid {
    Uuid::from_u128(number)
}

fn key(number: u128) -> Uuid {
    id(number + 1_000_000)
}

fn goiania() -> OfferedCity {
    OfferedCity {
        state: "GO".into(),
        name: "Goiânia".into(),
    }
}

fn anything() -> OfferedFilter {
    OfferedFilter {
        city: goiania(),
        category: None,
        district: None,
        min_price_cents: None,
        max_price_cents: None,
        min_bedrooms: None,
        min_parking_spaces: None,
        sort: OfferedSort::Newest,
    }
}

/// Ana offers, and Bia looks.
struct Scene {
    api: Api,
    offered: OfferedProperties,
    ana: Uuid,
    bia: CatalogueViewer,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        Self {
            offered: offered_properties(&api.context),
            bia: CatalogueViewer::admitted(bia, vec![bia, ana]),
            ana,
            api,
        }
    }

    async fn run(&self, sql: &str) {
        let done = sqlx::raw_sql(AssertSqlSafe(sql.to_owned()));
        let done = done.execute(&self.api.pool).await;
        done.unwrap_or_else(|error| panic!("{sql}: {error}"));
    }

    /// The offers of Ana with these numbers, to everybody.
    async fn offers(&self, (from, to): (u32, u32), city: &str) {
        let sql = SCENE
            .replace(":from", &from.to_string())
            .replace(":today::date", &format!("'{}'::date", today()))
            .replace(":to", &to.to_string())
            .replace(":a", &format!("'{}'", self.ana))
            .replace(":c", &format!("'{city}'"));
        self.run(&sql).await;
        for number in (from..=to).take(3) {
            let file_id = id(number.into());
            for width in [320, 1024, 1600] {
                let file = format!("property-photos/{file_id}/{width}.webp");
                let bytes = format!("{number} {width}").into_bytes();
                let put = self.api.storage.put(self.ana, &file, bytes, "image/webp");
                put.await.unwrap();
            }
        }
    }

    /// Bia asked for the address of this one, and nothing changed since.
    async fn asked(&self, number: u128) {
        let (offer, ana, bia) = (id(number), self.ana, self.bia.workspace_id());
        let sql = format!(
            "INSERT INTO properties.catalogue_accesses VALUES ('{offer}', '{ana}', '{bia}', 0, NULL)"
        );
        self.run(&sql).await;
    }

    async fn page(&self, viewer: &CatalogueViewer, filter: &OfferedFilter) -> Vec<i32> {
        let page = self.offered.offers.page(viewer, filter, 1).await.unwrap();
        page.items.iter().map(|card| card.code_number).collect()
    }

    async fn holds(&self, viewer: &CatalogueViewer, number: u128) -> Option<Vec<OfferedHold>> {
        let offer = self.offered.offers.offer(viewer, id(number)).await.unwrap();
        offer.map(|offer| offer.holds)
    }

    async fn photo(&self, number: u128, key: Uuid, width: u32) -> Option<Vec<u8>> {
        let photo = self.offered.photo(&self.bia, id(number), key, width);
        photo.await.unwrap()
    }

    async fn address(&self, asked: Date, epoch: i64) -> Option<OfferedAddress> {
        let offers = &self.offered.offers;
        offers
            .address(&self.bia, id(1), asked, epoch)
            .await
            .unwrap()
    }

    /// Whether Bia finds the offer 1, by everything that would say so.
    async fn is_seen(&self) -> bool {
        let offers = &self.offered.offers;
        let places = offers.places(&self.bia, Some(&goiania())).await.unwrap();
        let captor = offers.captor_of(&self.bia, id(1)).await.unwrap();
        let answers = [
            self.page(&self.bia, &anything()).await == [1],
            !places.cities.is_empty(),
            !places.categories.is_empty(),
            !places.districts.is_empty(),
            self.holds(&self.bia, 1).await.is_some(),
            self.photo(1, key(1), 320).await.is_some(),
            captor.is_some(),
            self.address(today(), 0).await.is_some(),
        ];
        assert_eq!(answers, [answers[0]; 8]);
        answers[0]
    }
}

#[sqlx::test(migrations = false)]
async fn each_reason_takes_it_out_of_every_answer_and_its_captor_reads_which(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 1), "Goiânia").await;
    scene.asked(1).await;
    let own = CatalogueViewer::admitted(scene.ana, vec![scene.ana]);
    assert!(scene.is_seen().await);
    assert_eq!(scene.holds(&own, 1).await, Some(vec![]));
    let yesterday = today() - Duration::DAY;
    let last_day = format!("authorizations SET ends_on = '{}'", today());
    let over = format!("authorizations SET ended_on = '{yesterday}'");
    let expired = format!("authorizations SET ends_on = '{yesterday}'");
    let later = format!(
        "authorizations SET starts_on = '{}'",
        today() + Duration::DAY
    );
    let begins = format!(
        "authorizations SET starts_on = '{}'",
        today() - Duration::days(30)
    );
    let no_file = "authorizations SET (file_name, storage_key, content_type, size_bytes, sent_at) = \
         (NULL, NULL, NULL, NULL, NULL)";
    let signed = "authorizations SET (file_name, storage_key, content_type, size_bytes, sent_at) = \
         ('a.pdf', 'signed/1', 'application/pdf', 10, now())";
    let other_file = "authorizations SET storage_key = 'signed/another'";
    let nobody = "authorizations SET ends_on = NULL, ended_on = NULL";
    let available = "properties SET status = 'available'";
    use OfferedHold::*;
    for (out, reason, back) in [
        ("properties SET status = 'sold'", Sold, available),
        ("properties SET status = 'rented'", Rented, available),
        ("properties SET status = 'off_market'", OffMarket, available),
        (
            "properties SET purpose = 'rent'",
            NoPrice,
            "properties SET purpose = 'sale'",
        ),
        (over.as_str(), NoAuthorization, nobody),
        (expired.as_str(), NoAuthorization, nobody),
        (later.as_str(), NoAuthorization, begins.as_str()),
        // Only the rental is in force.
        (
            "authorizations SET purpose = 'rent'",
            NoAuthorization,
            "authorizations SET purpose = 'sale_and_rent'",
        ),
        (no_file, AuthorizationWithoutFile, signed),
        (other_file, PartnersNotConfirmed, signed),
        (
            "catalogue_offers SET partners_authorization_id = property_id, partners_file_key = 'signed/0'",
            PartnersNotConfirmed,
            "catalogue_offers SET partners_file_key = 'signed/1'",
        ),
        (
            "site_listings SET is_checked = false",
            NotChecked,
            "site_listings SET is_checked = true",
        ),
        (
            "catalogue_offers SET held_at = now()",
            Held,
            "catalogue_offers SET held_at = NULL",
        ),
        (
            "catalogue_offers SET restored_from = now()",
            Restored,
            "catalogue_offers SET restored_from = NULL",
        ),
    ] {
        scene.run(&of_ana(&scene, out)).await;
        assert!(!scene.is_seen().await, "{out}");
        assert_eq!(scene.holds(&own, 1).await, Some(vec![reason]), "{out}");
        let photo = scene.offered.photo(&own, id(1), key(1), 320).await;
        assert!(photo.unwrap().is_some(), "{out}");
        scene.run(&of_ana(&scene, back)).await;
        assert!(scene.is_seen().await, "{back}");
    }

    // Still there on the last day, and reserved.
    for still in [last_day.as_str(), "properties SET status = 'reserved'"] {
        scene.run(&of_ana(&scene, still)).await;
        assert!(scene.is_seen().await, "{still}");
    }
    let offer = scene.offered.offers.offer(&scene.bia, id(1)).await;
    assert!(offer.unwrap().unwrap().card.is_reserved);
    let captor = scene.offered.offers.captor_of(&scene.bia, id(1)).await;
    let captor = captor.unwrap().unwrap();
    assert_eq!((captor.workspace_id, captor.is_reserved), (scene.ana, true));

    // Without a price or a ready photo there is no page, not even for the captor.
    for (out, back) in [
        (
            "site_listings SET sale_price_cents = NULL",
            "site_listings SET sale_price_cents = 1000",
        ),
        (
            "photos SET status = 'preparing', version_widths = '{}', version_heights = '{}'",
            "photos SET status = 'ready', version_widths = '{320}', version_heights = '{240}'",
        ),
    ] {
        scene.run(&of_ana(&scene, out)).await;
        assert!(!scene.is_seen().await, "{out}");
        assert_eq!(scene.holds(&own, 1).await, None, "{out}");
        scene.run(&of_ana(&scene, back)).await;
        assert!(scene.is_seen().await, "{back}");
    }
}

fn of_ana(scene: &Scene, change: &str) -> String {
    format!(
        "UPDATE properties.{change} WHERE workspace_id = '{}'",
        scene.ana
    )
}

/// What it leaves behind does not answer anybody, the captor included.
#[sqlx::test(migrations = false)]
async fn a_property_that_is_not_there_answers_nobody(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 1), "Goiânia").await;
    scene.asked(1).await;
    let own = CatalogueViewer::admitted(scene.ana, vec![scene.ana]);
    for (gone, back) in [
        (
            "properties SET deleted_at = now(), removed_by_member_id = id",
            "properties SET deleted_at = NULL, removed_by_member_id = NULL",
        ),
        (
            "properties SET anonymized_at = now(), status = 'off_market', title_is_manual = false",
            "properties SET anonymized_at = NULL, status = 'available'",
        ),
        (
            "properties SET leaving_since = now(), belongs_to = 'captor', captor_member_id = id",
            "properties SET leaving_since = NULL",
        ),
        (
            "properties SET leaving_since = now(), transferred_at = now()",
            "properties SET leaving_since = NULL, transferred_at = NULL",
        ),
    ] {
        scene.run(&of_ana(&scene, gone)).await;
        assert!(!scene.is_seen().await, "{gone}");
        assert_eq!(scene.holds(&own, 1).await, None, "{gone}");
        scene.run(&of_ana(&scene, back)).await;
        assert!(scene.is_seen().await, "{back}");
    }
    scene.run("DELETE FROM properties.catalogue_offers").await;
    assert!(!scene.is_seen().await);
}

#[sqlx::test(migrations = false)]
async fn only_who_is_in_the_audience_of_a_captor_who_takes_part_sees_it(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 2), "Goiânia").await;
    let [ana, bia] = [scene.ana, scene.bia.workspace_id()];
    let caio = CatalogueViewer::admitted(Uuid::now_v7(), vec![ana, bia]);
    let sql = format!(
        "UPDATE properties.catalogue_offers SET audience = 'chosen' WHERE id = '{}'; \
         INSERT INTO properties.catalogue_audiences VALUES ('{}', '{ana}', '{bia}')",
        id(1),
        id(1)
    );
    scene.run(&sql).await;
    assert_eq!(scene.page(&scene.bia, &anything()).await, [1, 2]);
    assert_eq!(scene.page(&caio, &anything()).await, [2]);
    assert_eq!(scene.holds(&caio, 1).await, None);
    let photo = scene.offered.photo(&caio, id(1), key(1), 320).await;
    assert_eq!(photo.unwrap(), None);

    // The captor opens the own one, and never finds it in the list nor in its filters.
    let own = CatalogueViewer::admitted(ana, vec![ana]);
    assert_eq!(scene.holds(&own, 1).await, Some(vec![]));
    assert_eq!(scene.page(&own, &anything()).await, Vec::<i32>::new());
    let places = scene.offered.offers.places(&own, Some(&goiania())).await;
    assert_eq!(places.unwrap(), OfferedPlaces::default());

    // Suspended, blocked or out of the list: the door does not name the captor.
    let without_ana = CatalogueViewer::admitted(bia, vec![bia]);
    assert_eq!(
        scene.page(&without_ana, &anything()).await,
        Vec::<i32>::new()
    );
    assert_eq!(scene.holds(&without_ana, 1).await, None);
    let photo = scene.offered.photo(&without_ana, id(1), key(1), 320).await;
    assert_eq!(photo.unwrap(), None);
    let captor = scene.offered.offers.captor_of(&without_ana, id(1)).await;
    assert_eq!(captor.unwrap(), None);

    // Many at once, by the same door.
    let ids = [id(1), id(2), id(99)];
    let captors = async |viewer: &CatalogueViewer| {
        let found = scene.offered.offers.captors_of(viewer, &ids).await.unwrap();
        let found = found.into_iter().map(|(id, one)| (id, one.workspace_id));
        found.collect::<BTreeMap<_, _>>()
    };
    let both = BTreeMap::from([(id(1), ana), (id(2), ana)]);
    assert_eq!(captors(&scene.bia).await, both);
    assert_eq!(captors(&caio).await, BTreeMap::from([(id(2), ana)]));
    assert_eq!(captors(&without_ana).await, BTreeMap::new());
    let ana_out = CatalogueViewer::admitted(ana, vec![bia]);
    assert_eq!(scene.holds(&ana_out, 1).await, None);
}

#[sqlx::test(migrations = false)]
async fn a_photo_opens_only_by_its_key_in_its_offer_and_in_a_width_that_is_shown(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 2), "Goiânia").await;
    let bytes = |text: &str| Some(text.as_bytes().to_vec());
    assert_eq!(scene.photo(1, key(1), 320).await, bytes("1 320"));
    assert_eq!(scene.photo(1, key(1), 1024).await, bytes("1 1024"));
    assert_eq!(scene.photo(2, key(2), 320).await, bytes("2 320"));
    for (offer, key, width) in [
        (1, key(2), 320),
        (2, key(1), 320),
        // The one of the site.
        (1, id(1), 320),
        (1, Uuid::nil(), 320),
        (3, key(1), 320),
        // The photo has it, and it is not shown.
        (1, key(1), 1600),
        (1, key(1), 640),
        (1, key(1), 0),
    ] {
        let found = scene.photo(offer, key, width).await;
        assert_eq!(found, None, "{offer} {key} {width}");
    }
    let offer = scene.offered.offers.offer(&scene.bia, id(1)).await;
    let offer = offer.unwrap().unwrap();
    let widths: Vec<u32> = offer.photos[0].sizes.iter().map(|one| one.width).collect();
    assert_eq!(
        (widths, offer.photos[0].catalogue_key),
        (vec![320, 1024], key(1))
    );
}

fn street(address: Option<OfferedAddress>) -> Option<String> {
    address.and_then(|address| address.street)
}

/// What a change of the address does is one transaction: before it, the old street with the old number; after it, only the
/// new number opens, and only the new street.
#[sqlx::test(migrations = false)]
async fn a_street_that_changes_never_leaves_with_the_old_number(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 1), "Goiânia").await;
    let old = Some("MARCA rua".to_string());
    assert_eq!(street(scene.address(today(), 0).await), None, "never asked");
    scene.asked(1).await;
    assert_eq!(street(scene.address(today(), 0).await), old);
    assert_eq!(street(scene.address(today(), 1).await), None);

    let mut tx = pool.begin().await.unwrap();
    sqlx::raw_sql(
        "UPDATE properties.properties SET street = 'Rua Nova Inventada'; \
         UPDATE properties.catalogue_accesses SET epoch = epoch + 1, epoch_cause = 'address'",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    assert_eq!(street(scene.address(today(), 0).await), old);
    assert_eq!(street(scene.address(today(), 1).await), None);
    tx.commit().await.unwrap();
    assert_eq!(street(scene.address(today(), 0).await), None);
    let new = Some("Rua Nova Inventada".to_string());
    assert_eq!(street(scene.address(today(), 1).await), new);

    // Typed back, the old number still opens nothing. Nor does the number of somebody else.
    scene
        .run("UPDATE properties.properties SET street = 'MARCA rua'")
        .await;
    assert_eq!(street(scene.address(today(), 0).await), None);
    let caio = CatalogueViewer::admitted(Uuid::now_v7(), vec![scene.ana]);
    let of_caio = scene.offered.offers.address(&caio, id(1), today(), 1).await;
    assert_eq!(street(of_caio.unwrap()), None);
    let own = CatalogueViewer::admitted(scene.ana, vec![scene.ana]);
    let of_ana = scene.offered.offers.address(&own, id(1), today(), 1).await;
    assert_eq!(street(of_ana.unwrap()), None);
}

/// Asked while another authorization was in force, one that takes the place by its first day has no transaction to raise
/// a number.
#[sqlx::test(migrations = false)]
async fn the_authorization_confirmed_was_in_force_on_every_day_since_the_request(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 1), "Goiânia").await;
    scene.asked(1).await;
    let ago = |days: i64| today() - Duration::days(days);
    assert!(scene.address(ago(30), 0).await.is_some());
    // Before the first day of the one confirmed.
    assert!(scene.address(ago(31), 0).await.is_none());

    let another = |number: u128, starts_on: Date, ended_on: Date| {
        format!(
            "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, \
             is_exclusive, starts_on, ended_on, registered_by_member_id, created_at) VALUES ('{0}', '{1}', '{2}', '{0}', \
             'sale', 'x', false, '{starts_on}', '{ended_on}', '{0}', now())",
            id(number),
            scene.ana,
            id(1)
        )
    };
    // It starts tomorrow: nothing changes until then.
    let tomorrow = today() + Duration::DAY;
    scene.run(&another(50, tomorrow, tomorrow)).await;
    assert!(scene.address(ago(5), 0).await.is_some());
    // One that was before it, and one that took its place for a day and is over.
    scene.run(&another(51, ago(60), ago(1))).await;
    assert!(scene.address(ago(5), 0).await.is_some());
    assert!(scene.address(ago(31), 0).await.is_none());
    scene.run(&another(52, ago(3), ago(3))).await;
    assert!(scene.address(ago(5), 0).await.is_none());
    assert!(scene.address(today(), 0).await.is_none());

    // Confirmed again under the last one, only what was asked since its first day opens.
    let confirmed = format!(
        "DELETE FROM properties.authorizations WHERE id = '{0}'; \
         UPDATE properties.authorizations SET starts_on = '{1}' WHERE id = '{2}'",
        id(52),
        ago(4),
        id(1)
    );
    scene.run(&confirmed).await;
    assert!(scene.address(ago(4), 0).await.is_some());
    assert!(scene.address(ago(5), 0).await.is_none());
}

/// Only another authorization ends what was released: the same one closes the address by the gate, and gives it back.
#[sqlx::test(migrations = false)]
async fn the_same_authorization_opens_the_address_again(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 1), "Goiânia").await;
    scene.asked(1).await;
    let yesterday = today() - Duration::DAY;
    let had = async || {
        let number = access_number(&pool, id(1), scene.bia.workspace_id(), yesterday).await;
        number.unwrap().unwrap().had_authorization
    };
    let expired = format!("ends_on = '{yesterday}'");
    let ended = format!("ended_on = '{yesterday}'");
    let file = "(file_name, storage_key, content_type, size_bytes, sent_at)";
    let no_file = format!("{file} = (NULL, NULL, NULL, NULL, NULL)");
    let signed = format!("{file} = ('a.pdf', 'signed/1', 'application/pdf', 10, now())");
    for (out, back) in [
        (expired.as_str(), "ends_on = NULL"),
        (ended.as_str(), "ended_on = NULL"),
        (no_file.as_str(), signed.as_str()),
    ] {
        for (change, opens) in [(out, false), (back, true)] {
            let change = format!("authorizations SET {change}");
            scene.run(&of_ana(&scene, &change)).await;
            let address = scene.address(yesterday, 0).await;
            assert_eq!((address.is_some(), had().await), (opens, true), "{change}");
        }
    }
    let other_file = "authorizations SET storage_key = 'signed/another'";
    scene.run(&of_ana(&scene, other_file)).await;
    assert!(scene.address(yesterday, 0).await.is_none() && !had().await);
}

#[sqlx::test(migrations = false)]
async fn nothing_marked_reaches_another_account_but_the_address_released(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 1), "Goiânia").await;
    scene.asked(1).await;
    let offers = &scene.offered.offers;
    let said = format!(
        "{:?} {:?} {:?}",
        offers.page(&scene.bia, &anything(), 1).await.unwrap(),
        offers.offer(&scene.bia, id(1)).await.unwrap().unwrap(),
        offers.places(&scene.bia, Some(&goiania())).await.unwrap()
    );
    assert!(
        said.contains("Casa 1") && said.contains("Clara e ventilada.") && said.contains("Sala")
    );
    for never in ["MARCA", "987654", "signed", "Deposit", "storage"] {
        assert!(!said.contains(never), "{never}: {said}");
    }

    let mark = |text: &str| Some(format!("MARCA {text}"));
    let expected = OfferedAddress {
        street: mark("rua"),
        street_number: mark("numero"),
        complement: mark("complemento"),
        block: mark("bloco"),
        unit: mark("unidade"),
        floor: Some(7),
        condominium_name: mark("condominio"),
        zip_code: mark("cep"),
        district: "Bairro 1".into(),
        city: "Goiânia".into(),
        state: "GO".into(),
    };
    assert!(scene.address(today(), 0).await == Some(expected));
}

/// Criteria 7 and 25, against what is asked for and against the schema: a new column is decided here.
#[sqlx::test(migrations = false)]
async fn every_column_was_decided_for_another_account(pool: PgPool) {
    crate::test_support::migrated(&pool).await;
    let named = |every: &str, table: &str| -> BTreeSet<String> {
        let words = every.split(|one: char| !(one.is_alphanumeric() || "._".contains(one)));
        let of_it = words.filter_map(|word| word.strip_prefix(table)?.strip_prefix('.'));
        of_it.map(String::from).collect()
    };
    let every = [CARD, DETAILS, ADDRESS, PLACES, CAPTOR, PHOTO].join(", ");
    let asked = |table: &str| named(&every, table);
    let set = |columns: &str| -> BTreeSet<String> {
        columns.split_whitespace().map(String::from).collect()
    };
    let released = "street street_number complement block unit floor condominium_name zip_code district city state";
    assert_eq!(asked("p"), set(&format!("{released} status")));
    for column in set(released) {
        let is_copied = PUBLIC.contains(&column.as_str());
        assert_ne!(is_copied, PRIVATE.contains(&column.as_str()), "{column}");
        assert_eq!(asked("l").contains(&column), is_copied, "{column}");
    }

    // `stored_photo` reads more, for the place of the file: what leaves the server is only its bytes.
    let of_server = "id workspace_id property_id development_id floor_plan_id file_id action_id sent_by_member_id \
         batch_id batch_place status caption content_type sha256 size_bytes logo_version attempts created_at";
    let stored = set(&format!("{of_server} version_widths version_heights"));
    assert_eq!(named(photo_row::COLUMNS, "ph"), stored);
    let never_of_photo = format!(
        "{of_server} position versions_bytes logo_started logo_ended next_attempt_at updated_at"
    );

    for (alias, table, answered, never) in [
        (
            "ph",
            "photos",
            "version_widths version_heights",
            never_of_photo.as_str(),
        ),
        // The key of the site is one of these, and never the one of the catalogue.
        (
            "sp",
            "site_listing_photos",
            "caption",
            "public_key workspace_id property_id photo_id",
        ),
        (
            "op",
            "catalogue_offer_photos",
            "offer_id catalogue_key",
            "workspace_id property_id photo_id",
        ),
        (
            "l",
            "site_listings",
            "code_number title description category sale_price_cents accepts_financing accepts_exchange \
             condominium_fee_cents property_tax_cents property_tax_period private_area total_area bedrooms suites \
             bathrooms parking_spaces rooms floors built_in furnished private_bathroom state city district",
            "is_chosen is_checked highlight_position checked_at checked_by_member_id published_at changed_at version \
             seen_photo_ids source_text_hash rent_cents guarantees available_from property_id workspace_id",
        ),
        (
            "o",
            "catalogue_offers",
            "id offered_at workspace_id",
            "property_id audience partners_authorization_id partners_file_key partners_confirmed_at \
             partners_confirmed_by_member_id held_at offered_by_member_id restored_from version",
        ),
    ] {
        assert_eq!(asked(alias), set(answered), "{table}");
        let columns: Vec<String> = sqlx::query_scalar(
            "SELECT column_name::text FROM information_schema.columns \
             WHERE table_schema = 'properties' AND table_name = $1",
        )
        .bind(table)
        .fetch_all(&pool)
        .await
        .unwrap();
        let decided = set(&format!("{answered} {never}"));
        assert_eq!(BTreeSet::from_iter(columns), decided, "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_and_orders_what_is_of_the_city(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 6), "Goiânia").await;
    scene.offers((7, 7), "goiania").await;
    scene.offers((8, 8), "Anápolis").await;
    let bia = &scene.bia;
    let list = async |change: &dyn Fn(&mut OfferedFilter)| {
        let mut filter = anything();
        change(&mut filter);
        scene.page(bia, &filter).await
    };
    assert_eq!(list(&|_| ()).await, [1, 2, 3, 4, 5, 6, 7]);
    let other_state = |filter: &mut OfferedFilter| filter.city.state = "SP".into();
    assert_eq!(list(&other_state).await, Vec::<i32>::new());
    assert_eq!(list(&|one| one.sort = OfferedSort::PriceDesc).await[0], 7);
    assert_eq!(list(&|one| one.sort = OfferedSort::PriceAsc).await[0], 1);
    // The smaller the number, the larger the area. Without a category, the newest first.
    let largest = |filter: &mut OfferedFilter| {
        filter.category = Some(Category::House);
        filter.sort = OfferedSort::AreaDesc;
    };
    assert_eq!(list(&largest).await, [1, 2, 3, 4, 5, 6, 7]);
    let flats = |filter: &mut OfferedFilter| filter.category = Some(Category::Flat);
    assert_eq!(list(&flats).await, Vec::<i32>::new());
    let district = |filter: &mut OfferedFilter| filter.district = Some("BAIRRO 1".into());
    assert_eq!(list(&district).await, [1, 4, 7]);
    let prices = |filter: &mut OfferedFilter| {
        filter.min_price_cents = Some(2000);
        filter.max_price_cents = Some(4000);
    };
    assert_eq!(list(&prices).await, [2, 3, 4]);
    assert_eq!(list(&|one| one.min_bedrooms = Some(3)).await, [3, 4]);
    assert_eq!(list(&|one| one.min_parking_spaces = Some(2)).await, [2, 5]);

    let places = scene.offered.offers.places(bia, None).await.unwrap();
    let names: Vec<&str> = places.cities.iter().map(|city| &*city.name).collect();
    assert_eq!((names.len(), names[0]), (2, "Anápolis"), "{names:?}");
    assert!(places.categories.is_empty() && places.districts.is_empty());
    let places = scene.offered.offers.places(bia, Some(&goiania())).await;
    let places = places.unwrap();
    assert_eq!(places.categories, [Category::House]);
    assert_eq!(places.districts, ["Bairro 0", "Bairro 1", "Bairro 2"]);
}

/// With thousands in the catalogue, the list has 10 pages, each offer in only one of them, and reads by the index of the
/// city.
#[sqlx::test(migrations = false)]
async fn thousands_of_offers_make_ten_pages(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    scene.offers((1, 130), "Goiânia").await;
    scene.offers((131, 3000), "Anápolis").await;
    scene.run("ANALYZE").await;
    let offers = &scene.offered.offers;
    let mut found = Vec::new();
    for page in 1..=10 {
        let page = offers.page(&scene.bia, &anything(), page).await.unwrap();
        assert_eq!(
            (page.items.len(), page.total, page.has_more),
            (12, 120, true)
        );
        found.extend(page.items.iter().map(|card| card.code_number));
    }
    assert_eq!(found, Vec::from_iter(1..=120));
    let after = offers.page(&scene.bia, &anything(), 11).await.unwrap();
    assert!(after.items.is_empty());

    let places = offers.places(&scene.bia, Some(&goiania())).await.unwrap();
    assert_eq!((places.cities.len(), places.districts.len()), (2, 3));

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    let mut sql = page_sql(&anything());
    // From the last one, so that `$1` never takes the start of `$10`.
    for number in (6..=11).rev() {
        sql = sql.replace(&format!("${number}"), "NULL");
    }
    let (bia, day) = (scene.bia.workspace_id(), today());
    for (place, value) in [
        ("$5", "'Goiânia'".to_string()),
        ("$4", "'GO'".into()),
        ("$3", format!("'{day}'::date")),
        ("$2", format!("ARRAY['{bia}', '{}']::uuid[]", scene.ana)),
        ("$1", format!("'{bia}'::uuid")),
    ] {
        sql = sql.replace(place, &value);
    }
    let sql = format!("EXPLAIN (FORMAT JSON) {sql}");
    let plan: Value = sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert!(
        plan.to_string().contains("site_listings_place_idx"),
        "{plan}"
    );
}

/// Criterion 56. The last day ends at midnight of Goiânia, which is 03:00 in UTC.
#[sqlx::test(migrations = false)]
async fn the_last_day_ends_at_midnight_of_goiania(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    scene.offers((1, 1), "Goiânia").await;
    scene.asked(1).await;
    let day = "authorizations SET starts_on = '2026-06-01', ends_on = '2026-06-10'";
    scene.run(&of_ana(&scene, day)).await;
    let clocks: [(fn() -> OffsetDateTime, bool); 2] = [
        (|| datetime!(2026-06-11 02:59:59 UTC), true),
        (|| datetime!(2026-06-11 03:00:00 UTC), false),
    ];
    for (now, is_open) in clocks {
        let offers = PostgresOfferedPropertyRepository {
            pool: pool.clone(),
            now,
        };
        scene.offered = OfferedProperties::new(Arc::new(offers), scene.api.storage.clone());
        assert_eq!(scene.holds(&scene.bia, 1).await.is_some(), is_open);
        let page = scene.page(&scene.bia, &anything()).await;
        assert_eq!(page.len(), usize::from(is_open));
        let asked_on = datetime!(2026-06-05 12:00 UTC).date();
        assert_eq!(scene.address(asked_on, 0).await.is_some(), is_open);
    }
}
