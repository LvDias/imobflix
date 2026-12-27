use shared_kernel::Storage;

use super::deal_properties::{buyer, close, deal, read, spawn, wait_for};
use super::property_owners::{
    Act, ActsMeanwhile, anonymize, contact, property, set_owners, takes_the_role,
};
use super::uploads::{JPG, upload};
use super::*;

const EVERY_LIST_STARTED: &str = "2026-01-01";

pub(super) async fn sent(
    router: &Router,
    session: &str,
    method: &str,
    uri: &str,
    body: Value,
) -> Value {
    let (status, answer) = call(router, session, method, uri, body).await;
    assert!((200..300).contains(&status), "{method} {uri}: {answer}");
    answer["data"].clone()
}

pub(super) fn id(data: &Value) -> String {
    data["id"].as_str().unwrap().into()
}

fn plan(name: &str) -> Value {
    json!({ "name": name, "category": "apartment", "private_area": "65.5", "bedrooms": 2,
        "availability": "available" })
}

/// A development with one floor plan, both at version 1, with the catalog at version 2.
pub(super) async fn launch(router: &Router, session: &str, name: &str) -> (String, String) {
    let body = json!({
        "action_id": Uuid::now_v7(), "name": name, "developer_name": "Construtora Exemplo",
        "category": "apartment", "state": "GO", "city": "Goiânia", "district": "Setor Bueno",
    });
    let created = id(&sent(router, session, "POST", "/api/developments", body).await);
    let body = json!({ "action_id": Uuid::now_v7(), "floor_plan": plan("2 quartos") });
    let plans = format!("/api/developments/{created}/floor-plans");
    let plan = id(&sent(router, session, "POST", &plans, body).await);
    (created, plan)
}

fn price_list(plan: &str, catalog_version: i64, ends_on: Value) -> Value {
    json!({
        "action_id": Uuid::now_v7(), "catalog_version": catalog_version,
        "starts_on": EVERY_LIST_STARTED, "ends_on": ends_on,
        "prices": [{ "floor_plan_id": plan, "price_cents": 59_600_000 }],
    })
}

pub(super) fn card(number: u8, development: &str, plan: Option<&str>) -> Value {
    json!({ "name": "Ana Cliente", "whatsapp": format!("629000000{number:02}"),
        "development_id": development, "floor_plan_id": plan })
}

pub(super) async fn linked(router: &Router, session: &str, card: Value) -> String {
    let (status, created) = deal(router, session, card).await;
    assert_eq!(status, 201, "{created}");
    format!("/api/deals/{}", id(&created["data"]))
}

#[sqlx::test(migrations = false)]
async fn a_launch_is_sold_from_the_card_to_the_closing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let (tower, plan) = launch(&router, &session, "Torre Inventada").await;
    let lists = format!("/api/developments/{tower}/price-lists");
    let expired = price_list(&plan, 2, json!("2026-01-31"));
    let list = id(&sent(&router, &session, "POST", &lists, expired).await);

    let late = linked(&router, &session, card(1, &tower, Some(&plan))).await;
    let late = read(&router, &session, &late).await["data"].clone();
    assert_eq!(late["value_cents"], Value::Null);
    let price = json!({ "price_cents": 59_600_000, "state": "expired", "ends_on": "2026-01-31" });
    assert_eq!(late["linked_development"]["current_price"], price);

    let mut right = price_list(&plan, 3, Value::Null);
    right.as_object_mut().unwrap().remove("action_id");
    let one = format!("{lists}/{list}");
    sent(&router, &session, "PUT", &one, right).await;
    let buyer = contact(&router, &session, buyer()).await;
    let body = json!({ "contact_id": buyer, "development_id": tower, "floor_plan_id": plan });
    let uri = linked(&router, &session, body).await;
    let seen = read(&router, &session, &uri).await["data"].clone();
    for (field, expected) in [
        ("property_title", json!("Torre Inventada, 2 quartos")),
        ("development", json!("Torre Inventada")),
        ("floor_plan", json!("2 quartos")),
        ("property_use", json!("residential")),
        ("property_type", json!("Apartamento")),
        ("value_cents", json!(59_600_000)),
        ("linked_property", Value::Null),
        (
            "linked_development",
            json!({
                "id": tower, "name": "Torre Inventada", "developer_name": "Construtora Exemplo",
                "is_removed": false,
                "floor_plan": { "id": plan, "name": "2 quartos", "is_removed": false },
                "unit_id": null,
                "current_price": { "price_cents": 59_600_000, "state": "in_force", "ends_on": null },
            }),
        ),
    ] {
        assert_eq!(seen[field], expected, "{field}");
    }
    let undecided = linked(&router, &session, card(3, &tower, None)).await;
    let undecided = read(&router, &session, &undecided).await["data"].clone();
    assert_eq!(undecided["property_title"], "Torre Inventada");
    assert_eq!(undecided["linked_development"]["floor_plan"], Value::Null);
    assert_eq!(undecided["value_cents"], Value::Null);

    let of_tower = format!("/api/deals?development_id={tower}");
    let found = read(&router, &session, &of_tower).await;
    assert_eq!(found["meta"]["total"], 3);
    let plans = || {
        let cards = found["data"].as_array().unwrap().iter();
        cards.map(|card| card["linked_floor_plan_id"].clone())
    };
    assert_eq!(plans().filter(|id| *id == json!(plan)).count(), 2);
    assert_eq!(plans().filter(Value::is_null).count(), 1);

    let (method, closing, body) = close(&uri, 1);
    sent(&router, &session, method, &closing, body).await;
    let closed = read(&router, &session, &uri).await["data"].clone();
    assert_eq!(closed["linked_development"]["id"], *tower);
    assert_eq!(closed["linked_development"]["current_price"], Value::Null);
    let body = json!({ "version": 2, "development_id": null });
    let refused = call(&router, &session, "PATCH", &uri, body).await;
    assert_eq!(refused.0, 409, "{}", refused.1);

    let removal = format!("/api/developments/{tower}/floor-plans/{plan}?version=1");
    let (status, answer) = call(&router, &session, "DELETE", &removal, Value::Null).await;
    assert_eq!(status, 204, "{answer}");
    let exports = format!("/api/contacts/{buyer}/exports");
    let exported = sent(&router, &session, "POST", &exports, json!({})).await;
    assert_eq!(exported["deals"][0]["developer"], "Construtora Exemplo");
    let after = read(&router, &session, &uri).await["data"].clone();
    assert_eq!(
        after["linked_development"]["floor_plan"]["is_removed"],
        true
    );
    assert_eq!(after["floor_plan"], "2 quartos");
    let cards = read(&router, &session, &of_tower).await["data"].clone();
    let cards = cards.as_array().unwrap().iter();
    let removed = cards.filter(|card| {
        card["linked_floor_plan_id"].is_null() && card["has_removed_floor_plan"] == true
    });
    assert_eq!(removed.count(), 2);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn only_a_development_of_the_account_is_linked_and_never_with_a_property(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (ana, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = ana.sign_in(&router).await;
    let (tower, plan) = launch(&router, &session, "Torre Inventada").await;
    let (park, _) = launch(&router, &session, "Parque Inventado").await;
    let mine = linked(&router, &session, card(1, &tower, Some(&plan))).await;
    let flat = property(&router, &session, json!({})).await;

    let mut both = card(2, &tower, None);
    both["property_id"] = json!(flat);
    let to_flat = json!({ "version": 1, "property_id": flat });
    let crossed = json!({ "version": 1, "development_id": park, "floor_plan_id": plan });
    for ((status, answer), field) in [
        (deal(&router, &session, both).await, "development_id"),
        (
            call(&router, &session, "PATCH", &mine, to_flat).await,
            "property_id",
        ),
        (
            call(&router, &session, "PATCH", &mine, crossed).await,
            "floor_plan_id",
        ),
    ] {
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }
    let both = sqlx::query("UPDATE customers.deals SET property_id = development_id");
    let refused = both.execute(&pool).await.unwrap_err();
    let refused = refused.into_database_error().unwrap();
    assert_eq!(refused.constraint(), Some("deals_one_link"));

    let other = bia.sign_in(&router).await;
    let unknown = card(3, &Uuid::now_v7().to_string(), None);
    let missing = deal(&router, &other, unknown).await;
    assert_eq!(missing.0, 422);
    let foreign = card(3, &tower, Some(&plan));
    assert_eq!(deal(&router, &other, foreign).await, missing);
    let of_tower = format!("/api/deals?development_id={tower}");
    assert_eq!(read(&router, &other, &of_tower).await["meta"]["total"], 0);
    assert_eq!(read(&router, &session, &of_tower).await["meta"]["total"], 1);

    let session = bia.sign_in(&router).await;
    takes_the_role(&pool, &bia, &ana, "finance").await;
    let refused = deal(&router, &session, card(4, &tower, None)).await;
    assert_eq!(refused.0, 403);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn turned_off_the_link_is_hidden_and_stays(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let on = router(pool.clone());
    let off = properties::switched(&pool, true, false, true);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&on).await;
    let (tower, plan) = launch(&on, &session, "Torre Inventada").await;
    let uri = linked(&on, &session, card(1, &tower, Some(&plan))).await;
    let flat = property(&on, &session, json!({})).await;
    let of_tower = format!("/api/deals?development_id={tower}");

    let hidden = ana.sign_in(&off).await;
    let seen = read(&off, &hidden, &uri).await["data"].clone();
    assert_eq!(seen["linked_development"], Value::Null);
    assert_eq!(seen["property_title"], "Torre Inventada, 2 quartos");
    let cards = read(&off, &hidden, "/api/deals").await["data"].clone();
    assert!(
        cards[0]
            .get("linked_floor_plan_id")
            .is_none_or(Value::is_null)
    );
    assert_eq!(cards[0]["has_removed_floor_plan"], false);
    for body in [
        json!({ "version": 1, "development_id": null }),
        json!({ "version": 1, "floor_plan_id": null }),
        json!({ "version": 1, "development_id": tower }),
    ] {
        let (status, answer) = call(&off, &hidden, "PATCH", &uri, body).await;
        assert_eq!(status, 422, "{answer}");
    }
    assert_eq!(get_as(&off, &hidden, &of_tower).await.0, 422);
    let body = json!({ "version": 1, "property_id": flat });
    let (status, answer) = call(&off, &hidden, "PATCH", &uri, body).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let body = json!({ "version": 1, "description": "Texto" });
    sent(&off, &hidden, "PATCH", &uri, body).await;

    let session = ana.sign_in(&on).await;
    let seen = read(&on, &session, &uri).await["data"].clone();
    assert_eq!(seen["linked_development"]["floor_plan"]["id"], *plan);
}

/// What happens to a development while a deal is being linked to it.
#[derive(Clone, Copy, Debug)]
enum Change {
    Priced,
    PlanRenamed,
    PlanRemoved,
    Removed,
}

#[sqlx::test(migrations = false)]
async fn a_link_and_a_change_of_its_development_wait_for_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for (round, (what, link_is_first)) in [
        Change::Priced,
        Change::PlanRenamed,
        Change::PlanRemoved,
        Change::Removed,
    ]
    .into_iter()
    .flat_map(|what| [(what, false), (what, true)])
    .enumerate()
    {
        let case = format!("{what:?}, link first: {link_is_first}");
        let (tower, plan_id) = launch(&router, &session, &format!("Torre {round}")).await;
        let number = 10 + u8::try_from(round).unwrap();
        let person = json!({ "name": "Ana Cliente", "whatsapp": format!("629000000{number}") });
        let uri = linked(&router, &session, person).await;
        let linking = || {
            let body = json!({ "version": 1, "development_id": tower, "floor_plan_id": plan_id });
            spawn(&router, &session, "PATCH", uri.clone(), body)
        };
        let of_tower = format!("/api/developments/{tower}");
        let of_plan = format!("{of_tower}/floor-plans/{plan_id}");
        let changing = || {
            let (method, uri, body) = match what {
                Change::Priced => (
                    "POST",
                    format!("{of_tower}/price-lists"),
                    price_list(&plan_id, 2, Value::Null),
                ),
                Change::PlanRenamed => (
                    "PUT",
                    of_plan.clone(),
                    json!({ "version": 1, "floor_plan": plan("3 quartos") }),
                ),
                Change::PlanRemoved => ("DELETE", format!("{of_plan}?version=1"), Value::Null),
                Change::Removed => ("DELETE", format!("{of_tower}?version=1"), Value::Null),
            };
            spawn(&router, &session, method, uri, body)
        };
        // Every write ends in the outbox: the first one stops there, still holding the development.
        let mut outbox = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE kernel.outbox IN EXCLUSIVE MODE")
            .execute(&mut *outbox)
            .await
            .unwrap();
        let first = if link_is_first { linking() } else { changing() };
        wait_for(&pool, "%INSERT INTO kernel.outbox%", 1).await;
        let second = if link_is_first { changing() } else { linking() };
        wait_for(&pool, "%properties.developments%", 1).await;
        outbox.commit().await.unwrap();
        let (first, second) = (first.await.unwrap(), second.await.unwrap());
        let (link, changed) = if link_is_first {
            (first, second)
        } else {
            (second, first)
        };
        assert!((200..300).contains(&changed.0), "{case} {changed:?}");
        let seen = read(&router, &session, &uri).await["data"].clone();
        if link_is_first {
            assert_eq!(link.0, 200, "{case} {link:?}");
            assert_eq!(seen["linked_development"]["id"], *tower, "{case}");
            assert_eq!(seen["value_cents"], Value::Null, "{case}");
            assert_eq!(seen["floor_plan"], "2 quartos", "{case}");
        } else {
            let code = &link.1["error"]["code"];
            assert_eq!((link.0, code), (409, &json!("conflict")), "{case}");
            assert_eq!(seen["linked_development"], Value::Null, "{case}");
            assert_eq!(seen["version"], 1, "{case}");
        }
    }
    app.close().await;
}

fn with_storage(app: &PgPool, storage: Arc<dyn Storage>) -> Router {
    let (auth, mut customers) = assistant_locks::contexts(app);
    customers.storage = storage;
    showing_the_active_account(http::router(
        app.clone(),
        auth,
        customers,
        assistant_on(),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ))
}

async fn send_image(router: &Router, session: &str, owner: &str) -> (u16, Value, bool) {
    let key = Uuid::now_v7();
    let uri = format!("{owner}/photos?action_id={key}&batch_id={key}&place=1");
    upload(router, session, ("POST", &uri), JPG.to_vec()).await
}

#[sqlx::test(migrations = false)]
async fn anonymizing_the_owner_of_a_property_leaves_the_images_of_the_developments(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let storage: Arc<dyn Storage> = Arc::new(InMemoryStorage::default());
    let router = with_storage(&app, storage.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let rui = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let rui = contact(&router, &session, rui).await;
    let flat = property(&router, &session, json!({})).await;
    let set = set_owners(&router, &session, &flat, (1, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let (tower, plan) = launch(&router, &session, "Torre Inventada").await;
    let tower = format!("/api/developments/{tower}");
    let plan = format!("{tower}/floor-plans/{plan}");
    for owner in [&format!("/api/properties/{flat}"), &tower, &plan] {
        let sent = send_image(&router, &session, owner).await;
        assert_eq!(sent.0, 201, "{owner} {}", sent.1);
    }

    assert_eq!(
        anonymize(&router, &session, &rui, "Rui Inventado").await,
        204
    );
    let left: Vec<(bool, i64)> = sqlx::query_as(
        "SELECT property_id IS NULL, count(*) FROM properties.photos GROUP BY property_id IS NULL",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(left, [(true, 2)]);
    let files = storage.list(ana.workspace_id, "property-photos").await;
    assert_eq!(files.unwrap().len(), 2);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn an_image_on_its_way_while_its_floor_plan_is_removed_leaves_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let (tower, plan) = launch(&router, &session, "Torre Inventada").await;
    let plan = format!("/api/developments/{tower}/floor-plans/{plan}");
    let storage: Arc<dyn Storage> = Arc::new(InMemoryStorage::default());
    let sending = with_storage(
        &app,
        Arc::new(ActsMeanwhile {
            storage: storage.clone(),
            router: router.clone(),
            session: session.clone(),
            act: Act::Delete(format!("{plan}?version=1")),
        }),
    );
    let refused = send_image(&sending, &session, &plan).await;
    assert_eq!((refused.0, refused.1), (409, json!("refused")));
    let photos: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(photos, 0);
    let files = storage.list(ana.workspace_id, "property-photos").await;
    assert!(files.unwrap().is_empty());
    app.close().await;
}
