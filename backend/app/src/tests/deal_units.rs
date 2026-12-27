use super::deal_developments::{card, id, launch, linked, sent};
use super::deal_properties::{buyer, close, read, spawn};
use super::property_owners::{anonymize, contact, shown_to_go};
use super::*;
use crate::property_members::properties_context;

const END: &str = "2999-01-05T14:00:00-03:00";

/// Who is signed in, with a development and its floor plan.
struct Launch<'a> {
    router: &'a Router,
    session: String,
    development: String,
    plan: String,
}

impl<'a> Launch<'a> {
    async fn new(router: &'a Router, pool: &PgPool) -> Self {
        let session = Person::ana(pool).await.sign_in(router).await;
        let (development, plan) = launch(router, &session, "Torre Inventada").await;
        Self {
            router,
            session,
            development,
            plan,
        }
    }

    async fn sent(&self, method: &str, uri: &str, body: Value) -> Value {
        sent(self.router, &self.session, method, uri, body).await
    }

    async fn unit(&self, number: &str) -> String {
        let units = format!("/api/developments/{}/units", self.development);
        let body = json!({ "action_id": Uuid::now_v7(),
            "unit": { "floor_plan_id": self.plan, "block": "A", "number": number } });
        let unit = id(&self.sent("POST", &units, body).await);
        format!("{units}/{unit}")
    }

    async fn deal(&self, number: u8, name: &str) -> String {
        let mut card = card(number, &self.development, Some(&self.plan));
        card["name"] = json!(name);
        linked(self.router, &self.session, card).await
    }

    /// Closed with this unit, whose reservation nobody answered.
    async fn won(&self, unit: &str) -> String {
        let buyer = contact(self.router, &self.session, buyer()).await;
        let card = json!({ "contact_id": buyer, "development_id": self.development, "floor_plan_id": self.plan });
        let deal = linked(self.router, &self.session, card).await;
        self.reserve(&deal, unit).await;
        let version = self.version(&deal).await.as_i64().unwrap();
        let (method, uri, body) = close(&deal, version);
        self.sent(method, &uri, body).await;
        deal
    }

    async fn customer(&self, deal: &str) -> String {
        let deal = read(self.router, &self.session, deal).await;
        let customer = &deal["data"]["parties"][0]["contact_id"];
        customer.as_str().unwrap().into()
    }

    async fn version(&self, uri: &str) -> Value {
        read(self.router, &self.session, uri).await["data"]["version"].clone()
    }

    async fn link(&self, deal: &str, unit: &str) {
        let version = self.version(deal).await;
        let body = json!({ "version": version, "unit_id": last(unit) });
        self.sent("PATCH", deal, body).await;
    }

    async fn reservation(&self, deal: &str, unit: &str) -> Value {
        json!({ "version": self.version(unit).await, "action_id": Uuid::now_v7(), "deal_id": last(deal),
            "ends_at": END, "accepts_missing_registration": true })
    }

    async fn reserve(&self, deal: &str, unit: &str) {
        self.link(deal, unit).await;
        let body = self.reservation(deal, unit).await;
        self.sent("POST", &format!("{unit}/reservation"), body)
            .await;
    }

    async fn release(&self, unit: &str) {
        let version = self.version(unit).await;
        let uri = format!("{unit}/reservation?version={version}");
        self.sent("DELETE", &uri, Value::Null).await;
    }

    async fn lose(&self, deal: &str) {
        let body = json!({ "version": self.version(deal).await, "reason": "price" });
        self.sent("POST", &format!("{deal}/lose"), body).await;
    }

    /// A closed deal has a route to open again, and a lost one goes back to an open stage of the board.
    async fn reopen(&self, deal: &str, route: &str) {
        let stages = read(self.router, &self.session, "/api/stages").await;
        let mut body =
            json!({ "version": self.version(deal).await, "stage_id": stages["data"][0]["id"] });
        match route {
            "reopen" => body["reason"] = json!("Desistiu"),
            _ => body["place"] = json!("first"),
        }
        self.sent("POST", &format!("{deal}/{route}"), body).await;
    }

    async fn exported(&self, customer: &str) -> Value {
        let exports = format!("/api/contacts/{customer}/exports");
        let exported = self.sent("POST", &exports, json!({})).await;
        exported["deals"][0]["units"].clone()
    }

    /// The situation, and the deal of its reservation.
    async fn shown(&self, unit: &str) -> (Value, Value) {
        let unit = read(self.router, &self.session, unit).await["data"].clone();
        (
            unit["situation"].clone(),
            unit["reservation"]["deal_id"].clone(),
        )
    }
}

fn last(uri: &str) -> &str {
    uri.rsplit('/').next().unwrap()
}

/// As if the day and time of every reservation had come.
async fn expire(pool: &PgPool) {
    sqlx::query("UPDATE properties.unit_reservations SET ends_at = now() - interval '1 second'")
        .execute(pool)
        .await
        .unwrap();
}

/// The reservations that have a deal, and the deals that have a unit.
async fn links(pool: &PgPool) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(deal_id) FROM properties.unit_reservations), \
         (SELECT count(unit_id) FROM customers.deals)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn anonymizing_takes_the_deal_out_of_every_reservation_open_or_closed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let deal = launch.deal(1, "Ana Cliente").await;
    let customer = launch.customer(&deal).await;
    let mut units = Vec::new();
    for number in ["101", "102", "103"] {
        let unit = launch.unit(number).await;
        launch.reserve(&deal, &unit).await;
        if number != "103" {
            launch.release(&unit).await;
        }
        units.push(unit);
    }

    let exported = launch.exported(&customer).await;
    let exported = exported.as_array().unwrap();
    let numbers: Vec<_> = exported.iter().map(|unit| &unit["number"]).collect();
    assert_eq!(numbers, ["101", "102", "103"]);
    let ended = exported.iter().map(|unit| {
        assert_eq!(unit["reservations"].as_array().unwrap().len(), 1);
        &unit["reservations"][0]["closed_as"]
    });
    let expected = [json!("released"), json!("released"), Value::Null];
    assert!(ended.eq(&expected));

    // The number leads to the buyer: the audit, which is not erased, has no way from the deal to the unit.
    let told: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM kernel.outbox")
        .fetch_all(&pool)
        .await
        .unwrap();
    for line in &told {
        let has_unit = units.iter().any(|unit| line.contains(last(unit)));
        assert!(!has_unit || !line.contains(last(&deal)), "{line}");
    }

    // One less than what goes: 409, and nothing changes.
    let uri = format!("/api/contacts/{customer}/anonymize");
    let shown = shown_to_go(&router, &launch.session, &customer, "Ana Cliente").await;
    assert_eq!(shown["leaving_unit_ids"].as_array().unwrap().len(), 3);
    for list in ["leaving_unit_ids", "leaving_reservation_ids"] {
        let mut fewer = shown.clone();
        fewer[list].as_array_mut().unwrap().pop().unwrap();
        let (status, answer) = call(&router, &launch.session, "POST", &uri, fewer).await;
        assert_eq!(
            (status, &answer["error"]["code"]),
            (409, &json!("conflict"))
        );
        assert_eq!(links(&pool).await, (3, 1));
    }
    let (status, answer) = call(&router, &launch.session, "POST", &uri, shown).await;
    assert_eq!(status, 204, "{answer}");

    assert_eq!(links(&pool).await, (0, 0));
    // The open one stays, and asks for an answer.
    let left = launch.shown(&units[2]).await;
    assert_eq!(left, (json!("deal_ended"), Value::Null));
    let audited: String =
        sqlx::query_scalar("SELECT string_agg(payload::text, ' ') FROM kernel.outbox WHERE payload::text LIKE '%anonymized%'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!units.iter().any(|unit| audited.contains(last(unit))));
    let other = launch.deal(2, "Rui Cliente").await;
    launch.reserve(&other, &units[2]).await;
    let taken = launch.shown(&units[2]).await;
    assert_eq!(taken, (json!("reserved"), json!(last(&other))));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_export_never_tells_that_another_customer_took_the_unit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let deal = launch.deal(1, "Ana Cliente").await;
    let customer = launch.customer(&deal).await;
    let unit = launch.unit("101").await;
    launch.reserve(&deal, &unit).await;
    expire(&pool).await;
    let other = launch.deal(2, "Rui Cliente").await;
    launch.reserve(&other, &unit).await;
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT closed_as FROM properties.unit_reservations WHERE closed_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.as_deref(), Some("replaced"));

    let exported = launch.exported(&customer).await;
    assert_eq!(exported[0]["reservations"].as_array().unwrap().len(), 1);
    assert_eq!(exported[0]["reservations"][0]["closed_as"], "released");
    assert!(!exported.to_string().contains("replaced"));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_reservation_made_after_the_preview_stops_the_erasure(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let deal = launch.deal(1, "Ana Cliente").await;
    let customer = launch.customer(&deal).await;
    let unit = launch.unit("101").await;
    launch.link(&deal, &unit).await;
    let seen = shown_to_go(&router, &launch.session, &customer, "Ana Cliente").await;
    launch.reserve(&deal, &unit).await;

    let uri = format!("/api/contacts/{customer}/anonymize");
    let (status, answer) = call(&router, &launch.session, "POST", &uri, seen).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict"))
    );
    assert_eq!(links(&pool).await, (1, 1));
    let name = read(
        &router,
        &launch.session,
        &format!("/api/contacts/{customer}"),
    )
    .await["data"]["name"]
        .clone();
    assert_eq!(name, "Ana Cliente");
    app.close().await;
}

/// A known limit of the product: the other buyer still needs it.
#[sqlx::test(migrations = false)]
async fn with_another_buyer_the_unit_stays_and_a_merge_moves_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let deal = launch.deal(1, "Ana Cliente").await;
    let customer = launch.customer(&deal).await;
    let unit = launch.unit("101").await;
    launch.reserve(&deal, &unit).await;
    let person = |name: &str, whatsapp: &str| json!({ "name": name, "whatsapp": whatsapp });
    let rui = contact(
        &router,
        &launch.session,
        person("Rui Cliente", "62900000002"),
    )
    .await;
    let twin = contact(
        &router,
        &launch.session,
        person("Rui Repetido", "62900000003"),
    )
    .await;
    let parties = json!([{ "contact_id": customer, "role": "buyer" }, { "contact_id": twin, "role": "buyer" }]);
    let body = json!({ "version": launch.version(&deal).await, "parties": parties });
    launch.sent("PATCH", &deal, body).await;
    let reserved = (json!("reserved"), json!(last(&deal)));

    let body = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    launch
        .sent("POST", &format!("/api/contacts/{rui}/merge"), body)
        .await;
    assert_eq!(launch.shown(&unit).await, reserved);

    let shown = shown_to_go(&router, &launch.session, &customer, "Ana Cliente").await;
    assert_eq!(shown["leaving_unit_ids"], json!([]));
    let status = anonymize(&router, &launch.session, &customer, "Ana Cliente").await;
    assert_eq!(status, 204);
    assert_eq!(launch.shown(&unit).await, reserved);
    let status = anonymize(&router, &launch.session, &rui, "Rui Cliente").await;
    assert_eq!(status, 204);
    assert_eq!(links(&pool).await, (0, 0));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_deal_that_ends_or_leaves_the_unit_lets_another_one_reserve(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let unit = launch.unit("101").await;
    let mut before = launch.deal(1, "Ana Cliente").await;
    launch.reserve(&before, &unit).await;
    for (number, ending) in [(2, "removed"), (3, "lost"), (4, "unlinked")] {
        let next = launch.deal(number, "Outro Cliente").await;
        launch.link(&next, &unit).await;
        let body = launch.reservation(&next, &unit).await;
        let reservation = format!("{unit}/reservation");
        let early = call(&router, &launch.session, "POST", &reservation, body.clone()).await;
        assert_eq!(early.0, 409, "{}", early.1);
        let version = launch.version(&before).await;
        let (method, uri, end) = match ending {
            "removed" => ("DELETE", format!("{before}?version={version}"), Value::Null),
            "lost" => (
                "POST",
                format!("{before}/lose"),
                json!({ "version": version, "reason": "price" }),
            ),
            _ => (
                "PATCH",
                before.clone(),
                json!({ "version": version, "unit_id": null }),
            ),
        };
        launch.sent(method, &uri, end).await;
        let (situation, _) = launch.shown(&unit).await;
        assert_eq!(situation, "deal_ended", "{ending}");
        let notices = "/api/developments/reservation-notices";
        let notices = read(&router, &launch.session, notices).await;
        assert_eq!(notices["data"][0]["unit"]["id"], last(&unit), "{ending}");
        launch.sent("POST", &reservation, body).await;
        let taken = launch.shown(&unit).await;
        assert_eq!(taken, (json!("reserved"), json!(last(&next))), "{ending}");
        before = next;
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_unit_sold_by_a_closed_deal_is_reserved_for_nobody_else_until_it_is_answered(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let unit = launch.unit("101").await;
    let won = launch.won(&unit).await;
    let shown = launch.shown(&unit).await;
    assert_eq!(shown, (json!("deal_ended"), json!(last(&won))));

    let other = launch.deal(2, "Rui Cliente").await;
    launch.link(&other, &unit).await;
    let reservation = format!("{unit}/reservation");
    let body = launch.reservation(&other, &unit).await;
    let (status, answer) = call(&router, &launch.session, "POST", &reservation, body).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains("foi fechado"), "{message}");
    assert_eq!(launch.shown(&unit).await, shown);

    launch.release(&unit).await;
    let body = launch.reservation(&other, &unit).await;
    launch.sent("POST", &reservation, body).await;
    let taken = launch.shown(&unit).await;
    assert_eq!(taken, (json!("reserved"), json!(last(&other))));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_unit_sold_by_a_closed_deal_is_not_removed_before_it_is_answered(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let unit = launch.unit("101").await;
    launch.won(&unit).await;
    let development = format!("/api/developments/{}", launch.development);
    for is_expired in [false, true] {
        if is_expired {
            expire(&pool).await;
        }
        for kept in [&unit, &development] {
            let removal = format!("{kept}?version={}", launch.version(kept).await);
            let refused = call(&router, &launch.session, "DELETE", &removal, Value::Null).await;
            assert_eq!(refused.0, 409, "{kept} {is_expired}");
            let message = refused.1["error"]["message"].as_str().unwrap();
            assert!(message.contains("foi fechado"), "{message}");
        }
        assert_eq!(launch.shown(&unit).await.0, "deal_ended");
    }

    let sale = json!({ "version": launch.version(&unit).await });
    launch.sent("PUT", &format!("{unit}/sale"), sale).await;
    for kept in [&unit, &development] {
        let removal = format!("{kept}?version={}", launch.version(kept).await);
        let removed = launch.sent("DELETE", &removal, Value::Null).await;
        let restoration = format!("{kept}/restoration");
        // Only the one of the unit reads it.
        let body = json!({ "version": removed["version"] });
        launch.sent("POST", &restoration, body).await;
        assert_eq!(launch.shown(&unit).await.0, "sold", "{kept}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_floor_plan_of_a_unit_stays_while_an_open_deal_has_the_unit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let unit = launch.unit("101").await;
    let deal = launch.deal(1, "Ana Cliente").await;
    launch.link(&deal, &unit).await;
    let plans = format!("/api/developments/{}/floor-plans", launch.development);
    let other = json!({ "action_id": Uuid::now_v7(), "floor_plan": { "name": "3 quartos",
        "category": "apartment", "bedrooms": 3, "availability": "available" } });
    let other = id(&launch.sent("POST", &plans, other).await);
    let body = |version: i64, plan: &str| {
        json!({ "version": version,
            "unit": { "floor_plan_id": plan, "block": "A", "number": "102" } })
    };

    let refused = call(&router, &launch.session, "PUT", &unit, body(1, &other)).await;
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("refused"))
    );
    assert!(!refused.1.to_string().contains(last(&deal)));
    launch.sent("PUT", &unit, body(1, &launch.plan)).await;

    launch.lose(&deal).await;
    let changed = launch.sent("PUT", &unit, body(2, &other)).await;
    assert_eq!(changed["floor_plan_id"], json!(other));

    // A limit of ADR 0004: the deal comes back with the unit and its old floor plan, until somebody chooses again.
    launch.reopen(&deal, "place").await;
    let version = launch.version(&deal).await;
    let chosen = json!({ "version": version, "floor_plan_id": other, "unit_id": last(&unit) });
    launch.sent("PATCH", &deal, chosen).await;
    let body = launch.reservation(&deal, &unit).await;
    launch
        .sent("POST", &format!("{unit}/reservation"), body)
        .await;
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_reopened_deal_has_its_reservation_again_unless_another_one_took_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let sold = launch.unit("101").await;
    let won = launch.won(&sold).await;
    launch.reopen(&won, "reopen").await;
    let again = launch.shown(&sold).await;
    assert_eq!(again, (json!("reserved"), json!(last(&won))));

    let lost = launch.deal(2, "Ana Cliente").await;
    let unit = launch.unit("102").await;
    launch.reserve(&lost, &unit).await;
    launch.lose(&lost).await;
    let other = launch.deal(3, "Rui Cliente").await;
    launch.reserve(&other, &unit).await;
    launch.reopen(&lost, "place").await;
    let taken = (json!("reserved"), json!(last(&other)));
    assert_eq!(launch.shown(&unit).await, taken);
    for (deal, unit) in [(&lost, &unit), (&other, &sold)] {
        launch.link(deal, unit).await;
        let body = launch.reservation(deal, unit).await;
        let reservation = format!("{unit}/reservation");
        let refused = call(&router, &launch.session, "POST", &reservation, body).await;
        assert_eq!(
            (refused.0, &refused.1["error"]["message"]),
            (409, &json!("Esta unidade acabou de ser reservada."))
        );
    }
    app.close().await;
}

/// The deal that loses the place is erased by one, while the other reads it: neither waits in a circle.
#[sqlx::test(migrations = false)]
async fn taking_an_expired_reservation_while_its_customer_is_erased_never_deadlocks(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    for round in 0..20_u8 {
        let deal = launch.deal(round + 1, "Ana Cliente").await;
        let customer = launch.customer(&deal).await;
        let unit = launch.unit(&round.to_string()).await;
        launch.reserve(&deal, &unit).await;
        expire(&pool).await;
        let other = launch.deal(round + 50, "Rui Cliente").await;
        launch.link(&other, &unit).await;
        let body = launch.reservation(&other, &unit).await;
        let shown = shown_to_go(&router, &launch.session, &customer, "Ana Cliente").await;

        let reservation = format!("{unit}/reservation");
        let taken = spawn(&router, &launch.session, "POST", reservation, body);
        let erasure = format!("/api/contacts/{customer}/anonymize");
        let erased = spawn(&router, &launch.session, "POST", erasure, shown);
        let (taken, erased) = (taken.await.unwrap(), erased.await.unwrap());
        assert_eq!(erased.0, 204, "{round}: {}", erased.1);
        // 409 when the erasure came first, because it changed the unit.
        assert!([200, 409].contains(&taken.0), "{round}: {}", taken.1);
        let of_erased: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.unit_reservations WHERE deal_id = $1",
        )
        .bind(last(&deal).parse::<Uuid>().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(of_erased, 0, "{round}");
        let expected = match taken.0 {
            200 => (json!("reserved"), json!(last(&other))),
            _ => (json!("deal_ended"), Value::Null),
        };
        assert_eq!(launch.shown(&unit).await, expected, "{round}");
    }
    app.close().await;
}

/// No role of an individual account is like this one today, so the actor is made here and the ports are the real ones.
#[sqlx::test(migrations = false)]
async fn who_does_not_see_the_deal_does_not_release_its_unit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    let unit = launch.unit("101").await;
    let deal = launch.deal(1, "Ana Cliente").await;
    launch.reserve(&deal, &unit).await;

    let (user_id, workspace_id): (Uuid, Uuid) =
        sqlx::query_as("SELECT user_id, workspace_id FROM auth.members")
            .fetch_one(&pool)
            .await
            .unwrap();
    let permissions = [
        "property:read",
        "property:write",
        "customer:read",
        "customer:write",
    ];
    let permissions = permissions.map(String::from).to_vec();
    let actor = Actor::new(user_id, workspace_id, permissions, Channel::Web);
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let customers = customers_context(&app, &auth);
    let context = properties_context(app.clone(), &auth, &customers, roomy());
    let limited = ::properties::units_router(&context).layer(axum::Extension(actor));

    let path = unit.strip_prefix("/api").unwrap();
    let version = launch.version(&unit).await;
    let release = format!("{path}/reservation?version={version}");
    let (status, answer) = call(&limited, "", "DELETE", &release, Value::Null).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    assert!(!answer.to_string().contains(last(&deal)));
    let still = launch.shown(&unit).await;
    assert_eq!(still, (json!("reserved"), json!(last(&deal))));

    // Without the deal, somebody has to be able to.
    let removal = format!("{deal}?version={}", launch.version(&deal).await);
    launch.sent("DELETE", &removal, Value::Null).await;
    let (status, answer) = call(&limited, "", "DELETE", &release, Value::Null).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["data"]["situation"], "available");
    app.close().await;
}

/// Who writes a unit takes the deal before it, and so does who erases: neither waits for the other in a circle.
#[sqlx::test(migrations = false)]
async fn answering_a_reservation_while_its_customer_is_erased_never_deadlocks(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let launch = Launch::new(&router, &pool).await;
    for round in 0..20_u8 {
        let deal = launch.deal(round + 1, "Ana Cliente").await;
        let customer = launch.customer(&deal).await;
        let unit = launch.unit(&round.to_string()).await;
        launch.reserve(&deal, &unit).await;
        let version = launch.version(&unit).await;
        let shown = shown_to_go(&router, &launch.session, &customer, "Ana Cliente").await;
        let (method, uri, body) = match round % 3 {
            0 => (
                "PUT",
                format!("{unit}/reservation"),
                json!({ "version": version, "ends_at": "2999-02-01T10:00:00-03:00" }),
            ),
            1 => (
                "DELETE",
                format!("{unit}/reservation?version={version}"),
                Value::Null,
            ),
            _ => ("PUT", format!("{unit}/sale"), json!({ "version": version })),
        };
        let answered = spawn(&router, &launch.session, method, uri, body);
        let erasure = format!("/api/contacts/{customer}/anonymize");
        let erased = spawn(&router, &launch.session, "POST", erasure, shown);
        let (answered, erased) = (answered.await.unwrap(), erased.await.unwrap());
        assert_eq!(erased.0, 204, "{round}: {}", erased.1);
        assert!([200, 409].contains(&answered.0), "{round}: {}", answered.1);
        assert_eq!(links(&pool).await, (0, 0), "{round}");
    }
    app.close().await;
}

/// Who removes takes the development and its units, and who erases only the units: neither waits in a circle.
#[sqlx::test(migrations = false)]
async fn removing_a_development_while_a_customer_of_it_is_erased_never_deadlocks(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let mut one = Launch::new(&router, &pool).await;
    for round in 0..20_u8 {
        let name = format!("Torre Inventada {round}");
        (one.development, one.plan) = launch(&router, &one.session, &name).await;
        let deal = one.deal(round + 1, "Ana Cliente").await;
        let customer = one.customer(&deal).await;
        for number in ["101", "102"] {
            let unit = one.unit(number).await;
            let other = one
                .deal(round * 2 + 30 + u8::from(number == "102"), "Rui Cliente")
                .await;
            one.reserve(&other, &unit).await;
        }
        let unit = one.unit("103").await;
        one.reserve(&deal, &unit).await;
        let is_expired = round % 2 == 0;
        if is_expired {
            expire(&pool).await;
        }
        let shown = shown_to_go(&router, &one.session, &customer, "Ana Cliente").await;
        let development = format!("/api/developments/{}", one.development);
        let removal = format!("{development}?version={}", one.version(&development).await);

        let removed = spawn(&router, &one.session, "DELETE", removal, Value::Null);
        let erasure = format!("/api/contacts/{customer}/anonymize");
        let erased = spawn(&router, &one.session, "POST", erasure, shown);
        let (removed, erased) = (removed.await.unwrap(), erased.await.unwrap());
        assert_eq!(erased.0, 204, "{round}: {}", erased.1);
        // The other two reservations are in force in the odd rounds, whoever came first.
        let expected = if is_expired { 204 } else { 409 };
        assert_eq!(removed.0, expected, "{round}: {}", removed.1);
        let (of_erased, still_open): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE r.deal_id = $1), count(*) FILTER (WHERE r.closed_at IS NULL) \
             FROM properties.unit_reservations r JOIN properties.units u ON u.id = r.unit_id \
             WHERE u.development_id = $2",
        )
        .bind(last(&deal).parse::<Uuid>().unwrap())
        .bind(one.development.parse::<Uuid>().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
        let expected = if is_expired { 0 } else { 3 };
        assert_eq!((of_erased, still_open), (0, expected), "{round}");
    }
    app.close().await;
}
