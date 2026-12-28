//! Section 9 of `docs/product/catalogue.md`: A offers to B and E, C takes part and was not chosen, D is out of the list.
use std::collections::BTreeMap;

use axum::body::to_bytes;
use axum::http::HeaderMap;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::date;

use super::*;
use crate::application::door::{ACT, LOOK};
use crate::application::ports::{
    AreaUnit, Broker, CataloguePhoto, Category, DeskDraft, DeskOffer, DeskRow, ImageSize,
    MissingItem, Offer, OfferAudience, OfferCard,
};
use crate::application::switches::{Creci, ReadingLimits};

const LIST: &str = "/catalogue/offers?state=GO&city=Goi%C3%A2nia";

struct World {
    pool: PgPool,
    catalogue: Arc<InMemoryCatalogue>,
    context: CatalogueContext,
    /// A, B, C, D and E. The user of each has the id of the account.
    accounts: [Uuid; 5],
    /// The one of A, to B and E, and then the ones of B, C, D and E, to everyone.
    offers: [Uuid; 5],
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
}

fn photo() -> CataloguePhoto {
    let sizes = [(320, 240), (1_024, 768)];
    let sizes = sizes.map(|(width, height)| ImageSize { width, height });
    CataloguePhoto {
        catalogue_key: Uuid::now_v7(),
        caption: Some("Sala".into()),
        sizes: sizes.into(),
    }
}

fn offer(captor: Uuid, district: String) -> Offer {
    let photos = vec![photo(), photo()];
    Offer {
        card: OfferCard {
            offer_id: Uuid::now_v7(),
            captor_workspace_id: captor,
            code_number: 42,
            title: "Apartamento de exemplo".into(),
            category: Category::Apartment,
            state: "GO".into(),
            city: "Goiânia".into(),
            district,
            is_reserved: false,
            price_cents: 50_000_000,
            private_area: Some(rust_decimal::Decimal::new(8_250, 2)),
            total_area: None,
            area_unit: AreaUnit::SquareMeter,
            bedrooms: Some(3),
            suites: Some(1),
            bathrooms: Some(2),
            parking_spaces: Some(2),
            cover: photos[0].clone(),
        },
        description: Some("Texto de exemplo.".into()),
        accepts_financing: true,
        accepts_exchange: false,
        condominium_fee_cents: Some(60_000),
        property_tax: None,
        rooms: None,
        floors: None,
        built_in: Some(2_015),
        furnished: None,
        private_bathroom: None,
        photos,
        offered_on: date!(2026 - 12 - 20),
        holds: Vec::new(),
    }
}

fn draft(offer: DeskOffer) -> DeskDraft {
    DeskDraft {
        row: DeskRow {
            property_id: Uuid::now_v7(),
            code_number: 42,
            title: "Apartamento de exemplo".into(),
            cover: Vec::new(),
            price_cents: Some(50_000_000),
            is_reserved: false,
            is_on_site: false,
            offer: Some(offer),
            holds: Vec::new(),
            authorization_ends_on: Some(date!(2027 - 06 - 30)),
            version: 1,
        },
        title: None,
        automatic_title: "Apartamento de exemplo".into(),
        description: None,
        property_description: None,
        photos: Vec::new(),
        has_askers: false,
        has_changed_text: false,
        new_photos: 0,
        source_hash: "x".into(),
    }
}

impl World {
    async fn new(pool: PgPool, limits: ReadingLimits) -> Self {
        shared_kernel::migrate(&pool).await.unwrap();
        crate::migrate(&pool).await.unwrap();
        let catalogue = Arc::<InMemoryCatalogue>::default();
        let accounts = [(); 5].map(|()| Uuid::now_v7());
        let mut offers = [Uuid::nil(); 5];
        let mut listed = BTreeMap::new();
        for (at, workspace_id) in accounts.into_iter().enumerate() {
            let creci = Creci::new("GO", &format!("1000{}", at + 1)).unwrap();
            if at != 3 {
                listed.insert(workspace_id, creci.clone());
            }
            catalogue.brokers.lock().unwrap().push(Broker {
                workspace_id,
                professional_name: format!("Pessoa Inventada {at}"),
                creci,
                is_company: false,
                cities: vec!["goiânia".into()],
            });
            let accepted = sqlx::query(
                "INSERT INTO catalogue.participants VALUES ($1, '+5562900000001', 1, now(), $1, 1)",
            );
            accepted.bind(workspace_id).execute(&pool).await.unwrap();
            let own = offer(workspace_id, format!("Setor {at}"));
            for photo in &own.photos {
                let bytes = format!("photo of {at}").into_bytes();
                let mut photos = catalogue.photos.lock().unwrap();
                photos.insert(photo.catalogue_key, bytes);
            }
            offers[at] = own.card.offer_id;
            catalogue.offers.lock().unwrap().push(own);
        }
        let chosen = vec![accounts[1], accounts[4]];
        let of_a = draft(DeskOffer {
            offer_id: offers[0],
            audience: OfferAudience::Chosen(chosen.clone()),
            restored_from: None,
        });
        catalogue.desk.lock().unwrap().push((accounts[0], of_a));
        let mut audiences = catalogue.audiences.lock().unwrap();
        audiences.insert(offers[0], chosen);
        drop(audiences);
        let context = CatalogueContext {
            pool: pool.clone(),
            switches: CatalogueSwitches {
                is_enabled: true,
                accounts: listed,
                limits,
            },
            ports: CataloguePorts {
                brokers: catalogue.clone(),
                offers: catalogue.clone(),
                addresses: catalogue.clone(),
                desk: catalogue.clone(),
                accesses: catalogue.clone(),
                limits: catalogue.clone(),
            },
        };
        Self {
            pool,
            catalogue,
            context,
            accounts,
            offers,
        }
    }

    async fn ask_with(
        &self,
        workspace_id: Uuid,
        permissions: &[&str],
        (method, uri): (&str, &str),
        body: &Value,
    ) -> Answer {
        let granted = permissions.iter().map(|one| one.to_string()).collect();
        let actor = Actor::new(workspace_id, workspace_id, granted, Channel::Web);
        let request = Request::builder().method(method).uri(uri);
        let request = request.header("content-type", "application/json");
        let request = request.body(Body::from(body.to_string())).unwrap();
        let router = router(&self.context).layer(Extension(actor));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Answer {
            status,
            headers,
            bytes: bytes.to_vec(),
        }
    }

    async fn ask(&self, workspace_id: Uuid, method: &str, uri: &str, body: Value) -> Answer {
        let both = [LOOK, ACT];
        self.ask_with(workspace_id, &both, (method, uri), &body)
            .await
    }

    async fn get(&self, workspace_id: Uuid, uri: &str) -> Answer {
        self.ask(workspace_id, "GET", uri, Value::Null).await
    }

    async fn status(&self, workspace_id: Uuid, uri: &str) -> u16 {
        self.get(workspace_id, uri).await.status
    }

    /// The offers in the list of this account, with the total.
    async fn listed(&self, workspace_id: Uuid) -> (Vec<Uuid>, u64) {
        let page = self.get(workspace_id, LIST).await;
        assert_eq!(page.status, 200);
        let page = page.json();
        let cards = page["data"].as_array().unwrap().iter();
        let ids = cards.map(|card| card["id"].as_str().unwrap().parse().unwrap());
        (ids.collect(), page["meta"]["total"].as_u64().unwrap())
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let counted = sqlx::query_scalar(sql).fetch_one(&self.pool);
        counted.await.unwrap()
    }

    async fn run(&self, sql: &'static str, workspace_id: Uuid) {
        let run = sqlx::query(sql).bind(workspace_id);
        run.execute(&self.pool).await.unwrap();
    }

    /// The cover and the other one.
    fn photos_of(&self, at: usize) -> [String; 2] {
        let offers = self.catalogue.offers.lock().unwrap();
        [0, 1].map(|photo| {
            let key = offers[at].photos[photo].catalogue_key;
            format!("{}/photos/{key}/320", page_of(self.offers[at]))
        })
    }

    /// The property of the offer of A, in the desk.
    fn desk(&self) -> String {
        let property_id = self.catalogue.desk.lock().unwrap()[0].1.row.property_id;
        format!("/catalogue/desk/{property_id}")
    }

    /// The numbers that A searched, each once.
    fn searches(&self) -> Vec<String> {
        let searches = self.catalogue.searches.lock().unwrap();
        assert!(
            searches
                .iter()
                .all(|(account, _)| *account == self.accounts[0])
        );
        let numbers = searches.iter().map(|(_, creci)| creci.number().into());
        numbers.collect()
    }
}

fn page_of(offer_id: Uuid) -> String {
    format!("/catalogue/offers/{offer_id}")
}

fn participation(version: i64, partner_whatsapp: &str) -> Value {
    json!({ "version": version, "partner_whatsapp": partner_whatsapp, "accepted_rules_version": 1 })
}

fn chosen(numbers: &[&str]) -> Value {
    let readers = numbers.iter();
    let readers = readers.map(|number| json!({ "state": "go", "number": number }));
    json!({
        "version": 1, "source_hash": "x", "title": null, "description": null, "photos": [], "is_checked": true,
        "is_on_site": false, "is_in_catalogue": true, "audience": "chosen",
        "readers": readers.collect::<Vec<_>>(), "confirms_partners": true,
    })
}

/// Every route of the participation, of the desk and of finding, each with what it takes.
fn routes(world: &World) -> Vec<(&'static str, String, Value)> {
    let desk = world.desk();
    let property_id = desk.rsplit('/').next().unwrap();
    let creci = json!({ "state": "GO", "number": "10002" });
    let confirmed = json!({ "offers": [{ "property_id": property_id, "version": 1 }] });
    let left = json!({ "version": 1, "readers": [creci] });
    let [cover, _] = world.photos_of(0);
    let joined = participation(1, "62 90000-0002");
    vec![
        ("GET", "/catalogue/participation".into(), Value::Null),
        ("PUT", "/catalogue/participation".into(), joined),
        ("POST", "/catalogue/brokers/search".into(), creci),
        ("GET", "/catalogue/desk".into(), Value::Null),
        ("GET", desk.clone(), Value::Null),
        ("PUT", desk.clone(), chosen(&["10002"])),
        ("DELETE", format!("{desk}?version=1"), Value::Null),
        ("POST", "/catalogue/desk/confirm".into(), confirmed),
        ("POST", format!("{desk}/confirm"), left),
        ("GET", "/catalogue/places".into(), Value::Null),
        ("GET", LIST.into(), Value::Null),
        ("GET", page_of(world.offers[0]), Value::Null),
        ("GET", cover, Value::Null),
    ]
}

#[sqlx::test(migrations = false)]
async fn who_is_out_of_the_list_gets_one_answer_in_every_route(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [_, _, _, d, _] = world.accounts;
    let mut answers = Vec::new();
    for (method, uri, body) in routes(&world) {
        // Also what is wrong, which inside has another answer.
        for body in [body, json!([])] {
            for permissions in [&[LOOK, ACT][..], &[]] {
                let answer = world.ask_with(d, permissions, (method, &uri), &body).await;
                assert_eq!(answer.status, 404, "{method} {uri}");
                answers.push((answer.headers, answer.bytes));
            }
        }
    }
    for uri in [
        "/catalogue/offers",
        "/catalogue/offers/42",
        "/catalogue/desk/42",
        "/catalogue/desk?page=0",
    ] {
        let answer = world.get(d, uri).await;
        assert_eq!(answer.status, 404, "{uri}");
        answers.push((answer.headers, answer.bytes));
    }
    let first = answers.remove(0);
    assert!(answers.iter().all(|answer| *answer == first));
    assert!(world.searches().is_empty());
    let kept = "SELECT count(*) FROM catalogue.daily_totals";
    assert_eq!(world.count(kept).await, 0);
}

#[sqlx::test(migrations = false)]
async fn who_may_only_look_reads_and_changes_nothing(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, ..] = world.accounts;
    for (method, uri, body) in routes(&world) {
        let looks = world.ask_with(a, &[LOOK], (method, &uri), &body).await;
        let expected = if method == "GET" { 200 } else { 403 };
        assert_eq!(looks.status, expected, "{method} {uri}");
        let nothing = world.ask_with(a, &[], (method, &uri), &body).await;
        assert_eq!(nothing.status, 403, "{method} {uri}");
    }
    assert_eq!(world.count("SELECT count(*) FROM kernel.outbox").await, 0);
    assert!(world.searches().is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_offer_to_others_is_as_one_that_never_existed(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, b, c, _, e] = world.accounts;
    let [of_a, of_b, of_c, of_d, of_e] = world.offers;
    let [cover, second] = world.photos_of(0);
    let nothing = Uuid::now_v7().to_string();
    let answer = |answer: Answer| (answer.status, answer.headers, answer.bytes);
    let never = answer(world.get(c, &page_of(Uuid::now_v7())).await);
    assert_eq!(never.0, 404);
    for uri in [
        page_of(of_a),
        page_of(of_d),
        "/catalogue/offers/42".into(),
        cover.replace(&of_a.to_string(), &nothing),
        cover.replace(&of_a.to_string(), &of_b.to_string()),
        cover.replace("/320", "/large"),
        cover,
        second,
    ] {
        assert_eq!(answer(world.get(c, &uri).await), never, "{uri}");
    }
    assert_eq!(world.listed(c).await, (vec![of_b, of_e], 2));
    assert_eq!(world.listed(b).await, (vec![of_a, of_c, of_e], 3));
    assert_eq!(world.listed(a).await, (vec![of_b, of_c, of_e], 3));
    let places = "/catalogue/places?state=GO&city=Goi%C3%A2nia";
    let places = world.get(c, places).await.json();
    let districts = json!(["Setor 1", "Setor 2", "Setor 4"]);
    assert_eq!(places["data"]["districts"], districts);
    assert_eq!(places["data"]["first_city"]["name"], "Goiânia");
    assert_eq!(world.status(e, &page_of(of_a)).await, 200);
    for uri in [LIST.to_string(), page_of(of_a)] {
        let read = String::from_utf8(world.get(b, &uri).await.bytes).unwrap();
        for id in world.accounts {
            assert!(!read.contains(&id.to_string()), "{read}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn an_offer_has_these_names_and_no_other(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, b, ..] = world.accounts;
    let card = "id code title category state city district is_reserved price_cents private_area total_area \
                area_unit bedrooms suites bathrooms parking_spaces captor cover";
    let page = "description accepts_financing accepts_exchange condominium_fee_cents property_tax rooms floors \
                built_in furnished private_bathroom photos captor_cities offered_on is_mine holds request";
    let whole = format!("{card} {page}");
    let assert_names = |value: &Value, expected: &str| {
        let mut names: Vec<&String> = value.as_object().unwrap().keys().collect();
        let mut expected: Vec<&str> = expected.split_whitespace().collect();
        names.sort_unstable();
        expected.sort_unstable();
        assert_eq!(names, expected);
    };

    let list = world.get(b, LIST).await.json();
    let first = &list["data"][0];
    assert_names(first, card);
    assert_names(&first["captor"], "professional_name creci");
    assert_names(&first["captor"]["creci"], "number state is_company");
    assert_names(&first["cover"], "caption images");
    let image = &first["cover"]["images"][0];
    let url = format!("/api{}", world.photos_of(0)[0]);
    assert_eq!(*image, json!({ "width": 320, "height": 240, "url": url }));
    assert_eq!(first["code"], "IM-0042");
    assert_eq!(first["private_area"], "82.5");
    let meta = json!({ "page": 1, "per_page": 12, "total": 3, "has_more": false });
    assert_eq!(list["meta"], meta);

    let uri = page_of(world.offers[0]);
    for (account, is_mine) in [(a, true), (b, false)] {
        let read = world.get(account, &uri).await.json();
        assert_names(&read["data"], &whole);
        assert_eq!(read["data"]["is_mine"], is_mine);
    }
}

#[sqlx::test(migrations = false)]
async fn a_block_closes_the_account_and_its_offers_at_once(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, b, ..] = world.accounts;
    let [of_a, _, of_c, _, of_e] = world.offers;
    let missing = vec![MissingItem::Photo];
    world.catalogue.missing.lock().unwrap().insert(a, missing);
    let page = page_of(of_a);
    let [cover, second] = world.photos_of(0);
    for uri in [&page, &cover, &second] {
        assert_eq!(world.status(b, uri).await, 200, "{uri}");
    }
    let block = "INSERT INTO catalogue.blocks VALUES ($1, now())";
    world.run(block, a).await;
    for uri in [&page, &cover, &second] {
        assert_eq!(world.status(b, uri).await, 404, "{uri}");
    }
    assert_eq!(world.listed(b).await, (vec![of_c, of_e], 2));
    for (method, uri, body) in routes(&world) {
        let answer = world.ask(a, method, &uri, body).await;
        if (method, uri.as_str()) == ("GET", "/catalogue/participation") {
            let expected = json!({
                "is_open": false, "is_blocked": true, "missing": [], "partner_whatsapp": null,
                "rules_version": 1, "accepted_rules_version": null, "has_offers": false, "version": 0,
            });
            assert_eq!(answer.json()["data"], expected);
        } else {
            assert_eq!(answer.status, 404, "{method} {uri}");
        }
    }
    let lift = "DELETE FROM catalogue.blocks WHERE workspace_id = $1";
    world.run(lift, a).await;
    assert_eq!(world.status(b, &page).await, 200);
}

#[sqlx::test(migrations = false)]
async fn other_rules_close_everything_until_they_are_accepted(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, b, ..] = world.accounts;
    let page = page_of(world.offers[0]);
    let other = "UPDATE catalogue.participants SET rules_version = 2 WHERE workspace_id = $1";
    world.run(other, a).await;
    assert_eq!(world.status(a, LIST).await, 404);
    assert_eq!(world.status(b, &page).await, 404);
    let uri = "/catalogue/participation";
    let read = world.get(a, uri).await.json();
    assert_eq!(read["data"]["is_open"], false);
    assert_eq!(read["data"]["accepted_rules_version"], 2);
    assert_eq!(read["data"]["has_offers"], true);

    let mut old = participation(1, "62 90000-0002");
    old["accepted_rules_version"] = json!(2);
    let refused = world.ask(a, "PUT", uri, old).await;
    assert_eq!(refused.status, 422);
    assert_eq!(refused.json()["error"]["field"], "accepted_rules_version");
    assert_eq!(world.status(b, &page).await, 404);

    // The second one is the first again, after a lost answer.
    for _ in 0..2 {
        let body = participation(1, "62 90000-0002");
        let accepted = world.ask(a, "PUT", uri, body).await;
        assert_eq!(accepted.status, 200);
        let accepted = accepted.json();
        assert_eq!(accepted["data"]["is_open"], true);
        assert_eq!(accepted["data"]["version"], 2);
        assert_eq!(accepted["data"]["partner_whatsapp"], "+5562900000002");
    }
    assert_eq!(world.status(b, &page).await, 200);
    let stale = participation(1, "62 90000-0003");
    assert_eq!(world.ask(a, "PUT", uri, stale).await.status, 409);
    assert_eq!(world.count("SELECT count(*) FROM kernel.outbox").await, 1);
    let told = "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%900000002%'";
    assert_eq!(world.count(told).await, 0);
}

#[sqlx::test(migrations = false)]
async fn two_that_come_in_at_the_same_instant_leave_one(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, ..] = world.accounts;
    let never = "DELETE FROM catalogue.participants WHERE workspace_id = $1";
    world.run(never, a).await;
    let uri = "/catalogue/participation";
    assert_eq!(world.get(a, uri).await.json()["data"]["version"], 0);
    let (one, two) = tokio::join!(
        world.ask(a, "PUT", uri, participation(0, "62 90000-0002")),
        world.ask(a, "PUT", uri, participation(0, "62 90000-0003")),
    );
    let mut statuses = [one.status, two.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
    assert_eq!(world.count("SELECT count(*) FROM kernel.outbox").await, 1);
}

#[sqlx::test(migrations = false)]
async fn past_a_number_nothing_is_shown_nor_counted(pool: PgPool) {
    let limits = ReadingLimits {
        shown_per_day: 2,
        opened_per_day: 1,
        ..ReadingLimits::default()
    };
    let world = World::new(pool, limits).await;
    let [_, b, c, ..] = world.accounts;
    let [of_a, of_b, of_c, _, of_e] = world.offers;
    let refused = world.get(b, LIST).await;
    assert_eq!(refused.status, 429);
    assert_eq!(refused.json()["error"]["code"], "daily_limit_reached");
    let wait: i64 = refused.headers["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=86_400).contains(&wait), "{wait}");
    let kept = "SELECT (SELECT count(*) FROM catalogue.showings) + (SELECT count(*) FROM catalogue.daily_totals)";
    assert_eq!(world.count(kept).await, 0);
    // The number is of each account, and C sees two.
    assert_eq!(world.listed(c).await, (vec![of_b, of_e], 2));

    assert_eq!(world.status(b, &page_of(of_a)).await, 200);
    assert_eq!(world.status(b, &page_of(of_c)).await, 429);
    assert_eq!(world.status(b, &world.photos_of(2)[0]).await, 404);
    assert_eq!(world.status(b, &page_of(of_a)).await, 200);
    // An own one is not counted.
    assert_eq!(world.status(b, &page_of(of_b)).await, 200);
    assert_eq!(
        world.count("SELECT count(*) FROM catalogue.readings").await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_photo_opens_as_far_as_its_offer_was_seen_until_yesterday(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, b, ..] = world.accounts;
    let [cover, second] = world.photos_of(0);
    let seen = async || {
        let cover = world.status(b, &cover).await;
        [cover, world.status(b, &second).await]
    };
    assert_eq!(world.status(a, &second).await, 200);
    assert_eq!(seen().await, [404, 404]);
    world.listed(b).await;
    assert_eq!(seen().await, [200, 404]);
    assert_eq!(world.status(b, &page_of(world.offers[0])).await, 200);
    assert_eq!(seen().await, [200, 200]);
    let read = world.get(b, &second).await;
    assert_eq!(read.headers["content-type"], "image/webp");
    assert_eq!(read.bytes, b"photo of 0");
    let wide = second.replace("/320", "/1600");
    assert_eq!(world.status(b, &wide).await, 404);

    let yesterday = "UPDATE catalogue.readings SET read_on = read_on - 1 WHERE workspace_id = $1";
    world.run(yesterday, b).await;
    assert_eq!(seen().await, [200, 200]);
    world.run(yesterday, b).await;
    assert_eq!(seen().await, [200, 404]);
    let days_ago = "UPDATE catalogue.showings SET shown_on = shown_on - 1 WHERE workspace_id = $1";
    world.run(days_ago, b).await;
    assert_eq!(seen().await, [200, 404]);
    world.run(days_ago, b).await;
    assert_eq!(seen().await, [404, 404]);
}

#[sqlx::test(migrations = false)]
async fn a_creci_has_the_same_refusal_whatever_the_reason_and_counts(pool: PgPool) {
    let mut world = World::new(pool, ReadingLimits::default()).await;
    let [a, _, c, _, _] = world.accounts;
    let uri = "/catalogue/brokers/search";
    let creci = |number: &str| json!({ "state": "go", "number": number });
    let found = world.ask(a, "POST", uri, creci(" 10.002 ")).await.json();
    let expected = json!({
        "professional_name": "Pessoa Inventada 1",
        "creci": { "number": "10002", "state": "GO", "is_company": false },
    });
    assert_eq!(found["data"], expected);
    for wrong in ["10001", "", "J"] {
        let refused = world.ask(a, "POST", uri, creci(wrong)).await;
        assert_eq!(refused.status, 422, "{wrong}");
    }
    // Of nobody, and of who is out of the list.
    let never = world.ask(a, "POST", uri, creci("99999")).await;
    let out = world.ask(a, "POST", uri, creci("10004")).await;
    // C has now the one of B: it is of two.
    let of_b = Creci::new("GO", "10002").unwrap();
    world.catalogue.brokers.lock().unwrap()[2].creci = of_b.clone();
    world.context.switches.accounts.insert(c, of_b);
    let twice = world.ask(a, "POST", uri, creci("10002")).await;
    assert_eq!(never.status, 404);
    for other in [out, twice] {
        assert_eq!(other.status, 404);
        assert_eq!(
            (&other.headers, &other.bytes),
            (&never.headers, &never.bytes)
        );
    }
    // B's was searched twice, and counts once.
    assert_eq!(world.searches(), ["10.002", "99999", "10004"]);
}

#[sqlx::test(migrations = false)]
async fn saving_counts_only_the_new_ones_and_takes_all_or_none(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [a, b, c, ..] = world.accounts;
    let uri = world.desk();
    let audience = || {
        let desk = world.catalogue.desk.lock().unwrap();
        desk[0].1.row.offer.clone().unwrap().audience
    };
    let before = audience();

    let many: Vec<String> = (0..31).map(|one| format!("2{one:04}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let mut nowhere = chosen(&[]);
    nowhere["is_in_catalogue"] = json!(false);
    for (body, field) in [
        (chosen(&[]), "readers"),
        (chosen(&many), "readers"),
        (chosen(&["10001"]), "readers"),
        (chosen(&["J"]), "readers"),
        (nowhere, "is_in_catalogue"),
    ] {
        let refused = world.ask(a, "PUT", &uri, body).await;
        assert_eq!(refused.status, 422);
        assert_eq!(refused.json()["error"]["field"], field);
    }
    // 21 new ones fit in no day. B, who is there already, is not one of them.
    let mut past_the_day = many[..21].to_vec();
    past_the_day.push("10002");
    let refused = world.ask(a, "PUT", &uri, chosen(&past_the_day)).await;
    assert_eq!(refused.status, 422);
    let message = refused.json()["error"]["message"].to_string();
    assert!(
        message.contains("até 20 corretores novos por dia"),
        "{message}"
    );
    assert!(world.searches().is_empty());

    let found = world.ask(
        a,
        "POST",
        "/catalogue/brokers/search",
        json!({ "state": "GO", "number": "10003" }),
    );
    assert_eq!(found.await.status, 200);
    // B is there already. The other is new, and is of who does not take part.
    for _ in 0..2 {
        let refused = world.ask(a, "PUT", &uri, chosen(&["10002", "10004"])).await;
        assert_eq!(refused.status, 422);
    }
    assert_eq!(audience(), before);
    let body = chosen(&["10002", "10.002", "10003"]);
    let saved = world.ask(a, "PUT", &uri, body).await;
    assert_eq!(saved.status, 200);
    assert_eq!(saved.json()["data"]["reader_count"], 2);
    // Neither the refused ones nor the saving of who was searched count again.
    assert_eq!(world.searches(), ["10003", "10004"]);
    assert_eq!(audience(), OfferAudience::Chosen(vec![b, c]));

    // Who does not take part now is only a number.
    let block = "INSERT INTO catalogue.blocks VALUES ($1, now())";
    world.run(block, c).await;
    let read = world.get(a, &uri).await.json();
    assert_eq!(read["data"]["absent_readers"], 1);
    let readers = read["data"]["readers"].as_array().unwrap();
    assert_eq!(readers.len(), 1);
    assert_eq!(readers[0]["professional_name"], "Pessoa Inventada 1");
    assert_eq!(world.status(b, &uri).await, 404);
}

#[sqlx::test(migrations = false)]
async fn an_invalid_query_is_refused_and_counts_nothing(pool: PgPool) {
    let world = World::new(pool, ReadingLimits::default()).await;
    let [_, b, ..] = world.accounts;
    for uri in [
        "/catalogue/offers".to_string(),
        "/catalogue/offers?state=GO&city=".into(),
        format!("{LIST}&page=0"),
        format!("{LIST}&page=11"),
        format!("{LIST}&min_bedrooms=5"),
        format!("{LIST}&max_price_cents=-1"),
        format!("{LIST}&sort=cheap"),
        "/catalogue/places?state=GO".into(),
        "/catalogue/desk?page=0".into(),
    ] {
        assert_eq!(world.status(b, &uri).await, 422, "{uri}");
    }
    let nothing = json!({ "offers": [] });
    let refused = world.ask(b, "POST", "/catalogue/desk/confirm", nothing);
    assert_eq!(refused.await.status, 422);
    let kept = "SELECT count(*) FROM catalogue.daily_totals";
    assert_eq!(world.count(kept).await, 0);
}
