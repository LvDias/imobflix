use std::collections::BTreeSet;

use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{
    Channel, OutboxEvent, PROPERTY_OFFER_ACCESS_ENDED, PROPERTY_OFFER_CLOSED, clock,
};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use time::Duration;
use time::macros::date;
use tower::ServiceExt;

use super::*;
use crate::application::door::RULES_VERSION;
use crate::application::fakes::InMemoryCatalogue;
use crate::application::ports::{
    AreaUnit, CataloguePhoto, Category, DeskDraft, DeskRow, EpochCause, FullAddress, ImageSize,
    Offer, OfferCard,
};
use crate::application::repositories::traits::{Ending, NewRequest, Party, RequestRepository};
use crate::application::switches::{CatalogueSwitches, Creci};
use crate::context::CataloguePorts;
use crate::enterprise::entities::AddressRequest;
use crate::infra::events::{OfferEndedConsumer, end_requests};

const STREET: &str = "Rua Marcada do Endereço";

#[derive(Clone, Copy)]
struct Account {
    id: Uuid,
    user_id: Uuid,
    name: &'static str,
    whatsapp: &'static str,
}

/// Section 9: A captures, B and E are chosen, C is in the catalogue and was not chosen, D is out of the list.
struct Scene {
    pool: PgPool,
    catalogue: Arc<InMemoryCatalogue>,
    context: CatalogueContext,
    a: Account,
    b: Account,
    c: Account,
    d: Account,
    e: Account,
    offer: Uuid,
}

type Answer = (u16, String, String);

fn offer_of(captor: Uuid, number: i32) -> Offer {
    let cover = CataloguePhoto {
        catalogue_key: Uuid::now_v7(),
        caption: None,
        sizes: vec![ImageSize {
            width: 320,
            height: 240,
        }],
    };
    Offer {
        card: OfferCard {
            offer_id: Uuid::now_v7(),
            captor_workspace_id: captor,
            code_number: number,
            title: "Apartamento inventado".into(),
            category: Category::Apartment,
            state: "GO".into(),
            city: "Goiânia".into(),
            district: "Setor Bueno".into(),
            is_reserved: false,
            price_cents: 65_000_000,
            private_area: None,
            total_area: None,
            area_unit: AreaUnit::SquareMeter,
            bedrooms: None,
            suites: None,
            bathrooms: None,
            parking_spaces: None,
            cover: cover.clone(),
        },
        description: None,
        accepts_financing: false,
        accepts_exchange: false,
        condominium_fee_cents: None,
        property_tax: None,
        rooms: None,
        floors: None,
        built_in: None,
        furnished: None,
        private_bathroom: None,
        photos: vec![cover],
        offered_on: date!(2026 - 12 - 20),
        holds: Vec::new(),
    }
}

fn address() -> FullAddress {
    FullAddress {
        street: Some(STREET.into()),
        street_number: Some("100".into()),
        complement: None,
        block: None,
        unit: Some("301".into()),
        floor: Some(3),
        condominium_name: None,
        zip_code: Some("74000000".into()),
        district: "Setor Bueno".into(),
        city: "Goiânia".into(),
        state: "GO".into(),
    }
}

impl Scene {
    async fn new(pool: PgPool) -> Self {
        shared_kernel::migrate(&pool).await.unwrap();
        crate::migrate(&pool).await.unwrap();
        let account = |name, whatsapp| Account {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            name,
            whatsapp,
        };
        let [a, b, c, d, e] = [
            account("Ana Exemplo", "+5562900000001"),
            account("Bruno Inventado", "+5562900000002"),
            account("Caio Inventado", "+5562900000003"),
            account("Dora Inventada", "+5562900000004"),
            account("Elisa Inventada", "+5562900000005"),
        ];
        let catalogue = Arc::<InMemoryCatalogue>::default();
        let mut switches = CatalogueSwitches {
            is_enabled: true,
            ..CatalogueSwitches::default()
        };
        for (number, account) in (1..).zip([a, b, c, d, e]) {
            let creci = Creci::parse(&format!("GO-1111{number}")).unwrap();
            if account.id != d.id {
                switches.accounts.insert(account.id, creci.clone());
            }
            catalogue.brokers.lock().unwrap().push(Broker {
                workspace_id: account.id,
                professional_name: account.name.into(),
                creci,
                is_company: false,
                cities: Vec::new(),
            });
            sqlx::query(
                "INSERT INTO catalogue.participants VALUES ($1, $2, $3, now(), gen_random_uuid(), 1)",
            )
            .bind(account.id)
            .bind(account.whatsapp)
            .bind(RULES_VERSION)
            .execute(&pool)
            .await
            .unwrap();
        }
        let ports = CataloguePorts {
            brokers: catalogue.clone(),
            offers: catalogue.clone(),
            addresses: catalogue.clone(),
            desk: catalogue.clone(),
            accesses: catalogue.clone(),
            limits: catalogue.clone(),
        };
        let mut scene = Self {
            context: CatalogueContext {
                pool: pool.clone(),
                switches,
                ports,
            },
            pool,
            catalogue,
            a,
            b,
            c,
            d,
            e,
            offer: Uuid::nil(),
        };
        scene.offer = scene.put_offer(42);
        scene.choose(vec![b.id, e.id]);
        scene
    }

    /// Of A, to everybody.
    fn put_offer(&self, number: i32) -> Uuid {
        let offer = offer_of(self.a.id, number);
        let id = offer.card.offer_id;
        self.catalogue.offers.lock().unwrap().push(offer);
        let addresses = &self.catalogue.addresses;
        addresses.lock().unwrap().insert(id, address());
        id
    }

    fn choose(&self, readers: Vec<Uuid>) {
        let audiences = &self.catalogue.audiences;
        audiences.lock().unwrap().insert(self.offer, readers);
    }

    async fn call_as(&self, actor: Actor, method: &str, path: &str, body: Value) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let router = crate::router(&self.context).layer(Extension(actor));
        let answer = router.oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let headers = format!("{:?}", answer.headers());
        let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
    }

    async fn raw(&self, who: Account, method: &str, path: &str, body: Value) -> Answer {
        let granted = ["property:read", "workspace:write"].map(String::from);
        let actor = Actor::new(who.user_id, who.id, granted.into(), Channel::Web);
        self.call_as(actor, method, path, body).await
    }

    async fn post(&self, who: Account, path: &str, body: Value) -> (u16, Value) {
        let (status, _, text) = self.raw(who, "POST", path, body).await;
        (status, serde_json::from_str(&text).unwrap())
    }

    async fn get(&self, who: Account, path: &str) -> Value {
        let path = format!("/catalogue/{path}");
        let (status, _, text) = self.raw(who, "GET", &path, json!({})).await;
        assert_eq!(status, 200, "{path} {text}");
        serde_json::from_str(&text).unwrap()
    }

    async fn ask_with(&self, who: Account, offer: Uuid, key: Uuid) -> (u16, Value) {
        let path = format!("/catalogue/offers/{offer}/requests");
        let body = json!({ "action_id": key, "reason": "customer" });
        self.post(who, &path, body).await
    }

    async fn ask(&self, who: Account, offer: Uuid) -> String {
        let (status, answer) = self.ask_with(who, offer, Uuid::now_v7()).await;
        assert_eq!(status, 201, "{answer}");
        answer["data"]["id"].as_str().unwrap().to_owned()
    }

    async fn act(&self, who: Account, id: &str, action: &str, version: i64) -> (u16, Value) {
        let path = format!("/catalogue/requests/{id}/{action}");
        let body = json!({ "version": version, "days": 15, "owner_agreed_version": 1 });
        self.post(who, &path, body).await
    }

    async fn released(&self, who: Account) -> String {
        let id = self.ask(who, self.offer).await;
        let (status, answer) = self.act(self.a, &id, "release", 1).await;
        assert_eq!(status, 200, "{answer}");
        id
    }

    async fn open(&self, who: Account, id: &str) -> u16 {
        self.act(who, id, "address", 0).await.0
    }

    /// Status, cause and whether the number of the asker is still there.
    async fn stored(&self, id: &str) -> (String, Option<String>, bool) {
        sqlx::query_as(
            "SELECT status, end_cause, asker_whatsapp IS NOT NULL FROM catalogue.address_requests WHERE id = $1",
        )
        .bind(Uuid::parse_str(id).unwrap())
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn status(&self, id: &str) -> (String, Option<String>) {
        let (status, cause, _) = self.stored(id).await;
        (status, cause)
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    /// As if the whole request had been made that many days before.
    async fn days_ago(&self, id: &str, days: i32) {
        sqlx::query(
            "UPDATE catalogue.address_requests SET asked_at = asked_at - make_interval(days => $2), \
             expires_at = expires_at - make_interval(days => $2), \
             answered_at = answered_at - make_interval(days => $2), released_until = released_until - $2 WHERE id = $1",
        )
        .bind(Uuid::parse_str(id).unwrap())
        .bind(days)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    fn raise(&self, reader: Account, cause: EpochCause) -> i64 {
        let mut accesses = self.catalogue.accesses.lock().unwrap();
        let access = accesses.get_mut(&(self.offer, reader.id)).unwrap();
        access.epoch += 1;
        access.cause = Some(cause);
        access.epoch
    }

    /// Whether the authorization confirmed was the one in force on every day.
    fn authorize(&self, reader: Account, had_authorization: bool) {
        let mut accesses = self.catalogue.accesses.lock().unwrap();
        let access = accesses.get_mut(&(self.offer, reader.id)).unwrap();
        access.had_authorization = had_authorization;
    }

    fn raise_account(&self, account: Account) {
        let mut epochs = self.catalogue.account_epochs.lock().unwrap();
        *epochs.entry(account.id).or_default() += 1;
    }

    /// Out of the catalogue by their own will, and back with what this returns.
    fn leave(&self, account: Account) -> Broker {
        let mut brokers = self.catalogue.brokers.lock().unwrap();
        let at = brokers
            .iter()
            .position(|broker| broker.workspace_id == account.id);
        brokers.remove(at.unwrap())
    }

    fn come_back(&self, broker: Broker) {
        self.catalogue.brokers.lock().unwrap().push(broker);
    }

    async fn deliver(&self, event_type: &str, payload: Value) {
        let event = OutboxEvent::new(self.a.id, event_type, payload);
        let consumer = OfferEndedConsumer::new(self.pool.clone());
        // An event may come twice.
        consumer.handle(&event).await.unwrap();
        consumer.handle(&event).await.unwrap();
    }

    async fn round(&self) -> u64 {
        end_requests(&self.context).await.unwrap()
    }
}

async fn wait_for_a_blocked_query(pool: &PgPool) {
    for _ in 0..500 {
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("no query waited for a lock");
}

fn assert_names(value: &Value, expected: &str) {
    let names: BTreeSet<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let expected: BTreeSet<&str> = expected.split_whitespace().collect();
    assert_eq!(names, expected);
}

fn words(status: &str, cause: &str) -> (String, Option<String>) {
    (status.into(), Some(cause.into()))
}

fn live(status: &str) -> (String, Option<String>) {
    (status.into(), None)
}

/// Criteria 45 and 49.
#[sqlx::test(migrations = false)]
async fn each_account_reaches_only_its_side_and_the_rest_does_not_exist(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, c, d, e, .. } = scene;
    let id = scene.released(b).await;
    let waiting = scene.ask(e, scene.offer).await;
    let nothing = Uuid::now_v7().to_string();

    let ask = |offer: &str| format!("/catalogue/offers/{offer}/requests");
    let of = |id: &str, action: &str| format!("/catalogue/requests/{id}/{action}");
    let body = json!({
        "action_id": Uuid::now_v7(), "reason": "visit", "version": 1, "days": 7, "owner_agreed_version": 1
    });
    let offer = scene.offer.to_string();
    let missing = scene.raw(c, "POST", &ask(&nothing), body.clone()).await;
    assert_eq!(missing.0, 404);

    // C asks for an offer that is not for it. Nobody answers, opens nor reads the request of others.
    let mut refused = vec![(c, ask(&offer))];
    for action in ["withdraw", "release", "refuse", "end", "address"] {
        refused.extend([(c, of(&id, action)), (c, of(&waiting, action))]);
    }
    for action in ["release", "refuse", "end"] {
        refused.extend([(b, of(&id, action)), (e, of(&waiting, action))]);
    }
    for action in ["withdraw", "address"] {
        refused.extend([(a, of(&id, action)), (e, of(&id, action))]);
    }
    // One that waits does not open.
    refused.extend([
        (e, of(&waiting, "address")),
        (b, of("not-an-id", "address")),
    ]);
    for (who, path) in refused {
        let answer = scene.raw(who, "POST", &path, body.clone()).await;
        assert_eq!(answer, missing, "{} {path}", who.name);
    }
    // Out of the list, whatever they send.
    for path in [
        ask(&offer),
        ask(&nothing),
        of(&id, "release"),
        of(&id, "address"),
    ] {
        for sent in [json!({}), json!("wrong"), body.clone()] {
            assert_eq!(scene.raw(d, "POST", &path, sent).await, missing, "{path}");
        }
    }
    for path in ["requests/sent", "requests/received?page=0", "notices"] {
        let path = format!("/catalogue/{path}");
        assert_eq!(scene.raw(d, "GET", &path, json!({})).await, missing);
    }
    for path in ["requests/sent", "requests/received"] {
        let page = scene.get(c, path).await;
        assert_eq!(page["data"], json!([]));
        assert_eq!(page["meta"]["total"], 0);
    }
    assert_eq!(scene.status(&id).await, live("released"));
    assert_eq!(scene.status(&waiting).await, live("open"));
    let days = "SELECT count(*) FROM catalogue.address_openings";
    assert_eq!(scene.count(days).await, 0);

    sqlx::query("INSERT INTO catalogue.blocks VALUES ($1, now())")
        .bind(b.id)
        .execute(&scene.pool)
        .await
        .unwrap();
    let blocked = scene.raw(b, "POST", &of(&id, "address"), json!({})).await;
    assert_eq!(blocked, missing);
}

#[sqlx::test(migrations = false)]
async fn who_only_looks_and_the_chat_neither_ask_nor_read_requests(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.ask(scene.b, scene.offer).await;
    let ask = format!("/catalogue/offers/{}/requests", scene.offer);
    let address = format!("/catalogue/requests/{id}/address");
    let with = |granted: &str, channel| {
        let granted = vec![granted.to_owned()];
        Actor::new(scene.b.user_id, scene.b.id, granted, channel)
    };
    for (method, path) in [
        ("POST", ask.as_str()),
        ("POST", address.as_str()),
        ("GET", "/catalogue/requests/sent"),
        ("GET", "/catalogue/requests/received"),
        ("GET", "/catalogue/notices"),
    ] {
        for actor in [
            with("property:read", Channel::Web),
            with("workspace:write", Channel::Assistant),
        ] {
            let answer = scene.call_as(actor, method, path, json!({})).await;
            assert_eq!(answer.0, 403, "{method} {path}");
        }
    }
    let request = Request::builder().uri("/catalogue/notices");
    let request = request.body(Body::empty()).unwrap();
    let router = crate::router(&scene.context);
    assert_eq!(router.oneshot(request).await.unwrap().status(), 401);
}

/// Criteria 28 and 47, and the journey of criterion 54.
#[sqlx::test(migrations = false)]
async fn each_side_reads_only_its_own_column(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, .. } = scene;
    let property_id = Uuid::now_v7();
    let draft = DeskDraft {
        row: DeskRow {
            property_id,
            code_number: 42,
            title: "Apartamento da Ana".into(),
            cover: Vec::new(),
            price_cents: None,
            is_reserved: false,
            is_on_site: false,
            offer: None,
            holds: Vec::new(),
            authorization_ends_on: None,
            version: 1,
        },
        title: None,
        automatic_title: "Apartamento da Ana".into(),
        description: None,
        property_description: None,
        photos: Vec::new(),
        has_askers: true,
        has_changed_text: false,
        new_photos: 0,
        source_hash: "x".into(),
    };
    scene.catalogue.desk.lock().unwrap().push((a.id, draft));

    let id = scene.ask(b, scene.offer).await;
    let notices = scene.get(a, "notices").await;
    assert_eq!(
        notices["data"],
        json!({ "offers_to_confirm": 0, "waiting_requests": 1, "lines": [
            { "kind": "asked", "request_id": id, "code": "IM-0042", "professional_name": b.name }
        ] })
    );
    let received = scene.get(a, "requests/received?situation=open").await;
    assert_eq!(received["waiting"], 1);
    let one = &received["data"][0];
    assert_names(
        one,
        "answered_at answered_by asked_at asker_creci asker_name asker_whatsapp code end_cause ended_at expires_at id \
         is_asker_erased opened_on property_id property_title reason released_until status version",
    );
    assert_eq!(one["asker_name"], b.name);
    assert_eq!(one["asker_creci"], "GO 11112");
    assert_eq!(one["asker_whatsapp"], b.whatsapp);
    assert_eq!(one["property_id"], json!(property_id));
    // Read in the list, it is news no more. It still waits.
    let notices = scene.get(a, "notices").await;
    assert_eq!(notices["data"]["lines"], json!([]));
    assert_eq!(notices["data"]["waiting_requests"], 1);

    let sent = scene.get(b, "requests/sent").await;
    assert_eq!(sent["data"][0]["captor_whatsapp"], Value::Null);
    let (status, answer) = scene.act(a, &id, "release", 1).await;
    assert_eq!(
        (status, &answer["data"]["status"]),
        (200, &json!("released"))
    );
    let until = clock::business_date(clock::now()) + Duration::days(15);
    assert_eq!(answer["data"]["released_until"], json!(until.to_string()));
    // Having read the list before the answer does not hide the answer.
    let notices = scene.get(b, "notices").await;
    assert_eq!(
        notices["data"]["lines"],
        json!([{ "kind": "released", "request_id": id, "code": "IM-0042", "professional_name": a.name }])
    );
    let sent = scene.get(b, "requests/sent?situation=released").await;
    let one = &sent["data"][0];
    assert_names(
        one,
        "answered_at asked_at can_ask_again_on captor captor_whatsapp code end_cause ended_at expires_at id offer_id \
         opened_on reason released_until status version",
    );
    assert_names(&one["captor"], "creci professional_name");
    assert_eq!(one["captor_whatsapp"], a.whatsapp);
    assert_eq!(one["offer_id"], json!(scene.offer));

    let (status, opened) = scene.act(b, &id, "address", 0).await;
    assert_eq!(status, 200);
    assert_names(
        &opened["data"],
        "block city complement condominium_name district floor released_until state street street_number unit zip_code",
    );
    assert_eq!(opened["data"]["street"], STREET);
    // The same day is one line, and each opening is in the audit of who opened.
    assert_eq!(scene.open(b, &id).await, 200);
    let today = clock::business_date(clock::now()).to_string();
    for (who, side) in [(a, "requests/received"), (b, "requests/sent")] {
        let page = scene.get(who, side).await;
        assert_eq!(page["data"][0]["opened_on"], json!([today]));
    }

    // Criteria 46 and 50: nothing of the address nor a name, and each record in the account of who acted.
    let events: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT workspace_id, payload::text FROM kernel.outbox")
            .fetch_all(&scene.pool)
            .await
            .unwrap();
    let of = |account: Account| {
        let own = events.iter().filter(move |(id, _)| *id == account.id);
        own.map(|(_, text)| text.as_str()).collect::<Vec<_>>()
    };
    let (of_a, of_b) = (of(a), of(b));
    assert_eq!((of_a.len(), of_b.len(), events.len()), (1, 3, 4));
    assert!(of_a[0].contains(&a.user_id.to_string()));
    assert!(!of_a[0].contains(&b.user_id.to_string()));
    for (_, text) in &events {
        for hidden in [STREET, "74000000", a.name, b.name, a.whatsapp, b.whatsapp] {
            assert!(!text.contains(hidden), "{text}");
        }
    }

    // The audience is not of B any more: neither the link nor who captured.
    scene.choose(Vec::new());
    let sent = scene.get(b, "requests/sent").await;
    for hidden in ["offer_id", "captor", "captor_whatsapp"] {
        assert_eq!(sent["data"][0][hidden], Value::Null, "{hidden}");
    }
}

/// Criteria 26, 48 and 60.
#[sqlx::test(migrations = false)]
async fn asking_is_one_for_each_key_and_has_its_limits(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, c, e, .. } = scene;
    let key = Uuid::now_v7();
    let (first, again) = tokio::join!(
        scene.ask_with(b, scene.offer, key),
        scene.ask_with(b, scene.offer, key)
    );
    assert_eq!((first.0, again.0), (201, 201));
    assert_eq!(first.1["data"]["id"], again.1["data"]["id"]);
    // The answer was lost and the offer left meanwhile: it is the same request, without its captor.
    let offers = std::mem::take(&mut *scene.catalogue.offers.lock().unwrap());
    let (status, answer) = scene.ask_with(b, scene.offer, key).await;
    assert_eq!((status, &answer["data"]["captor"]), (201, &Value::Null));
    *scene.catalogue.offers.lock().unwrap() = offers;
    let other = scene.put_offer(43);
    assert_eq!(scene.ask_with(b, other, key).await.0, 409);
    assert_eq!(scene.ask_with(b, scene.offer, Uuid::now_v7()).await.0, 409);
    assert_eq!(scene.ask_with(a, scene.offer, Uuid::now_v7()).await.0, 409);
    // The key is of one account, and what is sent beyond the contract changes nothing.
    let path = format!("/catalogue/offers/{}/requests", scene.offer);
    let body = json!({
        "action_id": key, "reason": "visit", "captor_workspace_id": c.id, "asker_workspace_id": c.id
    });
    assert_eq!(scene.post(e, &path, body).await.0, 201);
    let captors: Vec<Uuid> =
        sqlx::query_scalar("SELECT DISTINCT captor_workspace_id FROM catalogue.address_requests")
            .fetch_all(&scene.pool)
            .await
            .unwrap();
    assert_eq!(captors, [a.id]);

    let reserve = |is_reserved: bool| {
        let mut offers = scene.catalogue.offers.lock().unwrap();
        let offer = offers.iter_mut().find(|offer| offer.card.offer_id == other);
        offer.unwrap().card.is_reserved = is_reserved;
    };
    reserve(true);
    let (status, answer) = scene.ask_with(b, other, Uuid::now_v7()).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    reserve(false);

    // Five wait for the same captor, also when two arrive at the same instant.
    let mut ids = vec![first.1["data"]["id"].as_str().unwrap().to_owned()];
    for number in 50..53 {
        ids.push(scene.ask(b, scene.put_offer(number)).await);
    }
    let (one, two) = (scene.put_offer(60), scene.put_offer(61));
    let (one, two) = tokio::join!(
        scene.ask_with(b, one, Uuid::now_v7()),
        scene.ask_with(b, two, Uuid::now_v7())
    );
    let (stored, full) = if one.0 == 201 { (one, two) } else { (two, one) };
    assert_eq!((stored.0, full.0), (201, 409));
    let message = "Ana Exemplo ainda tem 5 pedidos seus para responder.";
    assert_eq!(full.1["error"]["message"], message);
    ids.push(stored.1["data"]["id"].as_str().unwrap().to_owned());

    // Ten in the day, also the ones that were withdrawn.
    for id in &ids {
        let (status, answer) = scene.act(b, id, "withdraw", 1).await;
        assert_eq!(
            (status, &answer["data"]["status"]),
            (200, &json!("withdrawn"))
        );
    }
    for number in 70..75 {
        scene.ask(b, scene.put_offer(number)).await;
    }
    let (status, answer) = scene.ask_with(b, other, Uuid::now_v7()).await;
    let code = &answer["error"]["code"];
    assert_eq!((status, code), (429, &json!("daily_limit_reached")));
}

/// Criterion 61.
#[sqlx::test(migrations = false)]
async fn a_refusal_says_from_which_day_and_nothing_else(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, e, .. } = scene;
    let id = scene.ask(b, scene.offer).await;
    let (status, answer) = scene.act(a, &id, "refuse", 1).await;
    assert_eq!(
        (status, &answer["data"]["status"]),
        (200, &json!("refused"))
    );
    assert_eq!(scene.stored(&id).await, ("refused".into(), None, false));
    let day = clock::business_date(clock::now()) + Duration::days(7);
    let sent = scene.get(b, "requests/sent").await;
    assert_eq!(sent["data"][0]["can_ask_again_on"], json!(day.to_string()));
    let (status, answer) = scene.ask_with(b, scene.offer, Uuid::now_v7()).await;
    assert_eq!(status, 409);
    let written = format!(
        "{:02}/{:02}/{}",
        day.day(),
        u8::from(day.month()),
        day.year()
    );
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains(&written), "{message}");
    // It is of who was refused alone.
    scene.ask(e, scene.offer).await;
    scene.days_ago(&id, 6).await;
    assert_eq!(scene.ask_with(b, scene.offer, Uuid::now_v7()).await.0, 409);
    scene.days_ago(&id, 1).await;
    scene.ask(b, scene.offer).await;
}

#[sqlx::test(migrations = false)]
async fn an_answer_needs_the_version_the_term_and_the_mark(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, .. } = scene;
    let id = scene.ask(b, scene.offer).await;
    let path = format!("/catalogue/requests/{id}/release");
    for (days, mark, field) in [
        (31, 1, "days"),
        (0, 1, "days"),
        (7, 0, "owner_agreed_version"),
        (7, 2, "owner_agreed_version"),
    ] {
        let body = json!({ "version": 1, "days": days, "owner_agreed_version": mark });
        let (status, answer) = scene.post(a, &path, body).await;
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }
    let without_mark = json!({ "version": 1, "days": 7 });
    assert_eq!(scene.post(a, &path, without_mark).await.0, 422);
    for action in ["release", "refuse"] {
        assert_eq!(scene.act(a, &id, action, 2).await.0, 409, "{action}");
    }
    assert_eq!(scene.act(a, &id, "end", 1).await.0, 409);
    assert_eq!(scene.act(a, &id, "release", 1).await.0, 200);
    // The answer was lost and it is sent again: it changed, and nothing happens twice.
    assert_eq!(scene.act(a, &id, "release", 1).await.0, 409);
    assert_eq!(scene.act(b, &id, "withdraw", 2).await.0, 409);
    assert_eq!(scene.act(a, &id, "refuse", 2).await.0, 409);
    assert_eq!(scene.act(a, &id, "end", 2).await.0, 200);
    assert_eq!(scene.act(a, &id, "end", 3).await.0, 409);
    let ended = ("ended".into(), Some("captor".into()), false);
    assert_eq!(scene.stored(&id).await, ended);
    assert_eq!(scene.open(b, &id).await, 404);
    // Another one may be asked for at once.
    scene.ask(b, scene.offer).await;
}

#[derive(Clone, Copy)]
enum Raised {
    Reader(EpochCause),
    Asker,
    Authorization,
}

/// Criterion 53, at once: with the consumer and the routine stopped.
#[sqlx::test(migrations = false)]
async fn an_old_number_neither_opens_nor_is_released_and_a_new_request_works(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, e, .. } = scene;
    let of_e = scene.released(e).await;
    let raise = |raised: Raised| match raised {
        Raised::Reader(cause) => {
            scene.raise(b, cause);
        }
        Raised::Asker => scene.raise_account(b),
        Raised::Authorization => scene.authorize(b, false),
    };
    for (raised, cause) in [
        (Raised::Reader(EpochCause::Address), "address"),
        (Raised::Reader(EpochCause::Audience), "audience"),
        (
            Raised::Reader(EpochCause::AuthorizationOrOwner),
            "authorization_or_owner",
        ),
        (Raised::Authorization, "authorization_or_owner"),
        (Raised::Asker, "participation"),
    ] {
        let waiting = scene.ask(b, scene.offer).await;
        raise(raised);
        assert_eq!(scene.act(a, &waiting, "release", 1).await.0, 409, "{cause}");
        assert_eq!(scene.status(&waiting).await, words("cancelled", cause));
        scene.authorize(b, true);

        let id = scene.released(b).await;
        assert_eq!(scene.open(b, &id).await, 200);
        raise(raised);
        assert_eq!(scene.open(b, &id).await, 404, "{cause}");
        assert_eq!(scene.status(&id).await, words("ended", cause));
        scene.authorize(b, true);

        // Asking with the old one still there ends it in the same step, with its cause.
        let old = scene.released(b).await;
        raise(raised);
        let id = scene.ask(b, scene.offer).await;
        assert_eq!(scene.status(&old).await, words("ended", cause));
        assert_eq!(scene.act(b, &id, "withdraw", 1).await.0, 200);
        scene.authorize(b, true);

        // Who stayed goes on opening. The day of B is emptied for the next case.
        assert_eq!(scene.open(e, &of_e).await, 200, "{cause}");
        sqlx::query(
            "UPDATE catalogue.address_requests SET asked_at = asked_at - interval '2 days' WHERE asker_workspace_id = $1",
        )
        .bind(b.id)
        .execute(&scene.pool)
        .await
        .unwrap();
    }
    // The account of the captor takes all of them.
    scene.raise_account(a);
    assert_eq!(scene.open(e, &of_e).await, 404);
    assert_eq!(scene.status(&of_e).await, words("ended", "participation"));
}

/// Criteria 18 and 29: the same authorization, only expired, shuts the gate, and only another one ends the release.
#[sqlx::test(migrations = false)]
async fn a_gate_that_is_only_shut_ends_nothing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let b = scene.b;
    let id = scene.released(b).await;
    let offers = std::mem::take(&mut *scene.catalogue.offers.lock().unwrap());
    assert_eq!(scene.open(b, &id).await, 404);
    assert_eq!(scene.round().await, 0);
    assert_eq!(scene.status(&id).await, live("released"));
    // The date of the authorization was extended.
    *scene.catalogue.offers.lock().unwrap() = offers;
    assert_eq!(scene.open(b, &id).await, 200);
    scene.authorize(b, false);
    assert_eq!(scene.open(b, &id).await, 404);
    let cause = "authorization_or_owner";
    assert_eq!(scene.status(&id).await, words("ended", cause));
}

#[sqlx::test(migrations = false)]
async fn a_page_reads_its_captors_once_and_each_row_has_its_own(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, .. } = scene;
    let released = scene.released(b).await;
    let waiting = scene.ask(b, scene.put_offer(43)).await;
    let hidden = scene.put_offer(44);
    let out = scene.ask(b, hidden).await;
    let audiences = &scene.catalogue.audiences;
    audiences.lock().unwrap().insert(hidden, Vec::new());
    let readings = || *scene.catalogue.pages_of_captors.lock().unwrap();
    let before = readings();
    let sent = scene.get(b, "requests/sent").await;
    assert_eq!(readings(), before + 1);
    let rows = sent["data"].as_array().unwrap().iter();
    let rows: Vec<_> = rows
        .map(|row| {
            let name = &row["captor"]["professional_name"];
            json!([row["id"], row["code"], name, row["captor_whatsapp"]])
        })
        .collect();
    let expected = [
        json!([out, "IM-0044", null, null]),
        json!([waiting, "IM-0043", a.name, null]),
        json!([released, "IM-0042", a.name, a.whatsapp]),
    ];
    assert_eq!(rows, expected);
}

/// Criteria 9, 28 and 29: before the routine too, each side reads the number of the other one only while the numbers of
/// the two accounts are the ones of when it was asked.
#[sqlx::test(migrations = false)]
async fn each_side_reads_the_whatsapp_only_with_the_numbers_of_when_it_was_asked(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, e, .. } = scene;
    let numbers = async |id: &str| {
        let read = async |who, side: &str, field: &str| {
            let page = scene.get(who, side).await;
            let mut rows = page["data"].as_array().unwrap().iter();
            rows.find(|row| row["id"] == id).unwrap()[field].clone()
        };
        let captor = read(b, "requests/sent", "captor_whatsapp").await;
        (captor, read(a, "requests/received", "asker_whatsapp").await)
    };
    for changed in [a, b] {
        let released = scene.released(b).await;
        let both = (json!(a.whatsapp), json!(b.whatsapp));
        assert_eq!(numbers(&released).await, both, "{}", changed.name);
        scene.raise_account(changed);
        let neither = (Value::Null, Value::Null);
        assert_eq!(numbers(&released).await, neither, "{}", changed.name);
        assert_eq!(scene.status(&released).await, live("released"));

        let waiting = scene.ask(b, scene.offer).await;
        let only_the_asker = (Value::Null, json!(b.whatsapp));
        assert_eq!(numbers(&waiting).await, only_the_asker, "{}", changed.name);
        scene.raise_account(changed);
        assert_eq!(numbers(&waiting).await, neither, "{}", changed.name);
        scene.round().await;
    }

    let of_e = scene.released(e).await;
    scene.raise_account(b);
    let page = scene.get(e, "requests/sent").await;
    assert_eq!(page["data"][0]["id"], json!(of_e));
    assert_eq!(page["data"][0]["captor_whatsapp"], a.whatsapp);
}

/// The pool is of the whole API: whoever waits for a lock of the requests leaves a connection for the others.
#[sqlx::test(migrations = false)]
async fn who_waits_for_a_lock_never_takes_the_whole_pool(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, .. } = scene;
    let id = Uuid::parse_str(&scene.released(b).await).unwrap();
    let small = PgPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(std::time::Duration::from_secs(2))
        .connect_with((*scene.pool.connect_options()).clone())
        .await
        .unwrap();
    let repository = Arc::new(PostgresRequestRepository::new(small));
    let party = Party::Asker(b.id);
    let request = repository.find(party, id).await.unwrap().unwrap();
    let new = || {
        let event = OutboxEvent::new(b.id, PROPERTY_OFFER_CLOSED, json!({}));
        NewRequest {
            action_id: Uuid::now_v7(),
            asked_by_member_id: b.user_id,
            request: AddressRequest {
                id: Uuid::now_v7(),
                ..request.clone()
            },
            dead: None,
            record: event,
        }
    };

    for kind in ["open", "end", "ask"] {
        let mut held = scene.pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM catalogue.address_requests FOR UPDATE")
            .execute(&mut *held)
            .await
            .unwrap();
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('catalogue.asking:' || $1::text, 0))",
        )
        .bind(b.id)
        .execute(&mut *held)
        .await
        .unwrap();
        let mut waiting = tokio::task::JoinSet::new();
        for _ in 0..6 {
            let (repository, new) = (repository.clone(), new());
            waiting.spawn(async move {
                match kind {
                    "open" => repository.lock(party, id).await.map(|_| ()),
                    "end" => {
                        let ending = Ending::Offer(new.request.offer_id);
                        repository.end(ending, clock::now()).await.map(|_| ())
                    }
                    _ => repository.ask(new).await.map(|_| ()),
                }
            });
        }
        wait_for_a_blocked_query(&scene.pool).await;
        // Time for all six to come.
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let read = repository.find(Party::Captor(a.id), id).await;
        assert!(read.is_ok_and(|found| found.is_some()), "{kind}");
        held.commit().await.unwrap();
        while let Some(done) = waiting.join_next().await {
            assert!(done.unwrap().is_ok(), "{kind}");
        }
    }
}

/// What happens after the address was read and before the request is locked.
#[sqlx::test(migrations = false)]
async fn what_ends_during_the_opening_gives_no_address(pool: PgPool) {
    let scene = Arc::new(Scene::new(pool).await);
    let b = scene.b;
    for step in ["the number goes up", "the captor ends it"] {
        let id = scene.released(b).await;
        let mut held = scene.pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM catalogue.address_requests FOR UPDATE")
            .execute(&mut *held)
            .await
            .unwrap();
        let opening = tokio::spawn({
            let scene = scene.clone();
            async move { scene.open(b, &id).await }
        });
        wait_for_a_blocked_query(&scene.pool).await;
        if step == "the number goes up" {
            scene.raise(b, EpochCause::Address);
        } else {
            sqlx::query(
                "UPDATE catalogue.address_requests SET status = 'ended', end_cause = 'captor', ended_at = now(), \
                 asker_whatsapp = NULL WHERE status = 'released'",
            )
            .execute(&mut *held)
            .await
            .unwrap();
        }
        held.commit().await.unwrap();
        assert_eq!(opening.await.unwrap(), 404, "{step}");
    }
    let days = "SELECT count(*) FROM catalogue.address_openings";
    assert_eq!(scene.count(days).await, 0);
    let revealed = "SELECT count(*) FROM kernel.outbox WHERE payload->>'action' = 'revealed'";
    assert_eq!(scene.count(revealed).await, 0);
}

#[sqlx::test(migrations = false)]
async fn no_address_leaves_when_the_day_or_the_audit_is_not_stored(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.released(scene.b).await;
    let path = format!("/catalogue/requests/{id}/address");
    for (break_it, repair) in [
        (
            "ALTER TABLE catalogue.address_openings ADD CONSTRAINT broken CHECK (false)",
            "ALTER TABLE catalogue.address_openings DROP CONSTRAINT broken",
        ),
        (
            "ALTER TABLE kernel.outbox ADD CONSTRAINT broken CHECK (payload->>'action' <> 'revealed')",
            "ALTER TABLE kernel.outbox DROP CONSTRAINT broken",
        ),
    ] {
        sqlx::query(break_it).execute(&scene.pool).await.unwrap();
        let (status, _, text) = scene.raw(scene.b, "POST", &path, json!({})).await;
        assert_eq!(status, 500);
        assert!(!text.contains(STREET), "{text}");
        let days = "SELECT count(*) FROM catalogue.address_openings";
        assert_eq!(scene.count(days).await, 0);
        sqlx::query(repair).execute(&scene.pool).await.unwrap();
    }
    assert_eq!(scene.open(scene.b, &id).await, 200);
}

/// Criterion 52, and a release at the same instant as a refusal.
#[sqlx::test(migrations = false)]
async fn of_two_at_the_same_instant_one_wins_and_nothing_opens_after_a_closing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, e, .. } = scene;
    let id = scene.ask(b, scene.offer).await;
    let (released, refused) = tokio::join!(
        scene.act(a, &id, "release", 1),
        scene.act(a, &id, "refuse", 1)
    );
    let mut answers = [released.0, refused.0];
    answers.sort_unstable();
    assert_eq!(answers, [200, 409]);

    let id = scene.ask(e, scene.offer).await;
    scene.catalogue.offers.lock().unwrap().clear();
    let closed = json!({ "offer_id": scene.offer });
    tokio::join!(
        scene.act(a, &id, "release", 1),
        scene.deliver(PROPERTY_OFFER_CLOSED, closed)
    );
    assert_eq!(scene.open(e, &id).await, 404);
    let (status, cause, has_whatsapp) = scene.stored(&id).await;
    assert!(
        ["cancelled", "ended"].contains(&status.as_str()),
        "{status}"
    );
    assert_eq!(
        (cause.as_deref(), has_whatsapp),
        (Some("offer_closed"), false)
    );
}

/// The event may be late: a request made after it has the number of now.
#[sqlx::test(migrations = false)]
async fn an_event_ends_only_the_requests_with_a_smaller_number(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { b, e, .. } = scene;
    let old = scene.released(b).await;
    let of_e = scene.released(e).await;
    let epoch = scene.raise(b, EpochCause::Audience);
    let ended = |epoch: i64, cause: &str| json!({ "offer_id": scene.offer, "reader_workspace_id": b.id, "epoch": epoch, "cause": cause });
    let event_type = PROPERTY_OFFER_ACCESS_ENDED;
    scene.deliver(event_type, ended(epoch, "audience")).await;
    assert_eq!(scene.status(&old).await, words("ended", "audience"));
    let new = scene.ask(b, scene.offer).await;
    scene.deliver(event_type, ended(epoch, "audience")).await;
    assert_eq!(scene.status(&new).await, live("open"));
    // The first cause stays, and who the event does not name keeps the release.
    scene.deliver(event_type, ended(epoch + 1, "address")).await;
    assert_eq!(scene.status(&old).await, words("ended", "audience"));
    assert_eq!(scene.status(&new).await, words("cancelled", "address"));
    assert_eq!(scene.status(&of_e).await, live("released"));

    let consumer = OfferEndedConsumer::new(scene.pool.clone());
    for (event_type, payload) in [
        (event_type, ended(9, "sold")),
        (event_type, json!({ "offer_id": scene.offer })),
        (PROPERTY_OFFER_CLOSED, json!({})),
    ] {
        let event = OutboxEvent::new(scene.a.id, event_type, payload);
        assert!(consumer.handle(&event).await.is_err());
    }
}

/// Criterion 53, with tolerance.
#[sqlx::test(migrations = false)]
async fn who_leaves_and_is_back_between_two_rounds_keeps_the_release(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, e, .. } = scene;
    let of_e = scene.released(e).await;
    let mut id = scene.released(b).await;
    for who in [b, a] {
        assert_eq!(scene.round().await, 0);
        let broker = scene.leave(who);
        assert_eq!(scene.open(b, &id).await, 404);
        assert_eq!(scene.status(&id).await, live("released"));
        scene.come_back(broker);
        assert_eq!(scene.open(b, &id).await, 200);

        let broker = scene.leave(who);
        assert!(scene.round().await > 0);
        scene.come_back(broker);
        assert_eq!(scene.open(b, &id).await, 404);
        assert_eq!(scene.status(&id).await, words("ended", "participation"));
        id = scene.released(b).await;
    }
    // A left, and that ended the one of E too.
    assert_eq!(scene.status(&of_e).await, words("ended", "participation"));
}

#[sqlx::test(migrations = false)]
async fn turned_off_nothing_opens_and_nothing_ends_by_it(pool: PgPool) {
    let mut scene = Scene::new(pool).await;
    let Scene { a, b, e, .. } = scene;
    let id = scene.released(b).await;
    let of_e = scene.released(e).await;
    scene.context.switches.is_enabled = false;
    assert_eq!(scene.open(b, &id).await, 404);
    assert_eq!(scene.round().await, 0);
    // The routine goes on for who left by their own will.
    let broker = scene.leave(e);
    assert_eq!(scene.round().await, 1);
    scene.come_back(broker);
    scene.context.switches.is_enabled = true;
    assert_eq!(scene.open(b, &id).await, 200);
    assert_eq!(scene.open(e, &of_e).await, 404);

    // New rules that nobody accepted yet end nothing either. A suspension does, also after it was lifted.
    for (rules, account, ended) in [(RULES_VERSION + 1, None, 0), (RULES_VERSION, Some(a), 1)] {
        sqlx::query("UPDATE catalogue.participants SET rules_version = $1")
            .bind(rules)
            .execute(&scene.pool)
            .await
            .unwrap();
        if let Some(account) = account {
            scene.raise_account(account);
        }
        assert_eq!(scene.round().await, ended);
    }
    assert_eq!(scene.status(&id).await, words("ended", "participation"));

    // Emptying the list is not the way to turn it off.
    let id = scene.released(b).await;
    scene.context.switches.accounts.clear();
    assert_eq!(scene.round().await, 1);
    assert_eq!(scene.status(&id).await, words("ended", "participation"));
}

/// Criterion 56, and two servers at the same instant.
#[sqlx::test(migrations = false)]
async fn past_its_date_it_reads_as_ended_before_and_after_the_routine(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, e, .. } = scene;
    let id = scene.released(b).await;
    let waiting = scene.ask(e, scene.offer).await;
    scene.days_ago(&id, 15).await;
    assert_eq!(scene.open(b, &id).await, 200);
    scene.days_ago(&id, 1).await;
    scene.days_ago(&waiting, 7).await;
    assert_eq!(scene.open(b, &id).await, 404);
    assert_eq!(scene.act(a, &waiting, "release", 1).await.0, 409);
    assert_eq!(scene.act(a, &id, "end", 2).await.0, 409);
    assert_eq!(scene.status(&id).await, live("released"));

    let read = async || {
        let released = scene.get(a, "requests/received?situation=released").await;
        assert_eq!(released["meta"]["total"], 0);
        let received = scene.get(a, "requests/received?situation=closed").await;
        assert_eq!(received["waiting"], 0);
        let sent = scene.get(b, "requests/sent").await;
        let mut rows = received["data"].as_array().unwrap().clone();
        for row in &rows {
            assert_eq!(row["asker_whatsapp"], Value::Null);
        }
        rows.extend(sent["data"].as_array().unwrap().clone());
        assert_eq!(rows.len(), 3);
        for row in &mut rows {
            assert_eq!(row["end_cause"], "date");
            row["version"] = Value::Null;
        }
        rows
    };
    let before = read().await;
    let (one, two) = tokio::join!(scene.round(), scene.round());
    assert_eq!(one + two, 2);
    let by_date = |status: &str| (status.to_owned(), Some("date".to_owned()), false);
    assert_eq!(scene.stored(&id).await, by_date("ended"));
    assert_eq!(scene.stored(&waiting).await, by_date("cancelled"));
    assert_eq!(read().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_request_past_its_date_is_not_in_the_way_and_keeps_that_cause(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.ask(scene.b, scene.offer).await;
    scene.days_ago(&id, 7).await;
    scene.ask(scene.b, scene.offer).await;
    assert_eq!(scene.status(&id).await, words("cancelled", "date"));
    let id = scene.released(scene.e).await;
    scene.days_ago(&id, 16).await;
    let closed = json!({ "offer_id": scene.offer });
    scene.deliver(PROPERTY_OFFER_CLOSED, closed).await;
    assert_eq!(scene.status(&id).await, words("ended", "date"));
}

/// Criterion 53: what the asker receives is the same whatever the cause, but for a restore and the date.
#[sqlx::test(migrations = false)]
async fn only_the_captor_reads_the_cause(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let Scene { a, b, .. } = scene;
    let id = scene.released(b).await;
    assert_eq!(scene.act(a, &id, "end", 2).await.0, 200);
    let mut of_asker = Vec::new();
    for cause in [
        "captor",
        "offer_closed",
        "authorization_or_owner",
        "address",
        "audience",
        "participation",
        "account_erased",
        "restore",
        "date",
    ] {
        sqlx::query("UPDATE catalogue.address_requests SET end_cause = $1")
            .bind(cause)
            .execute(&scene.pool)
            .await
            .unwrap();
        let received = scene.get(a, "requests/received").await;
        assert_eq!(received["data"][0]["end_cause"], cause);
        let sent = "/catalogue/requests/sent";
        of_asker.push(scene.raw(b, "GET", sent, json!({})).await);
    }
    let (others, own) = of_asker.split_at(7);
    assert!(others.iter().all(|answer| *answer == others[0]));
    assert!(own[0].2.contains(r#""end_cause":"restore""#));
    assert!(own[1].2.contains(r#""end_cause":"date""#));

    // Criterion 40: the account of who asked was erased, and the captor keeps to whom it was given.
    sqlx::query(
        "UPDATE catalogue.address_requests SET asker_workspace_id = NULL, asked_by_member_id = NULL",
    )
    .execute(&scene.pool)
    .await
    .unwrap();
    let received = scene.get(a, "requests/received").await;
    let one = &received["data"][0];
    assert_eq!(one["is_asker_erased"], true);
    assert_eq!(one["asker_name"], b.name);
}
