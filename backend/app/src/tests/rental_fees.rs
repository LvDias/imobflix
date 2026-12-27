//! What a rental earns for the broker, from the record of the month to the entry of the book.

use super::commissions::{business_book, give_access};
use super::customer_ownership::agency;
use super::properties::configured;
use super::property_owners::takes_the_role;
use super::property_rentals::{ready, registered};
use super::restore::{empty_database, keep_from, run};
use super::*;

struct Scene {
    pool: PgPool,
    app: PgPool,
    router: Router,
    ana: Person,
    session: String,
    rental: String,
    book: Value,
    category: Value,
}

/// A rental of 2.500, with a fee of 10%, from 16/01/2026: the first month is 16 of 31 days, so it is worth
/// 1.290,32 with a fee of 129,03. A fixed fee would be whole in it (docs/product/rentals-monthly.md, 16).
/// The answer is its address, in version 2.
pub(super) async fn rental_with_months(
    router: &Router,
    session: &str,
    management: Value,
) -> String {
    let ready = ready(router, session).await;
    let changes = json!({ "starts_on": "2026-01-16", "management": management,
        "brokerage_cents": 100_000 });
    let (rental, _) = registered(router, session, &ready, changes).await;
    let control =
        json!({ "rental_version": 1, "first_month": "2026-01", "charged_month": "previous" });
    let uri = format!("{rental}/month-control");
    let (status, saved) = call(router, session, "PUT", &uri, control).await;
    assert_eq!(status, 200, "{saved}");
    rental
}

pub(super) fn through_the_broker() -> Value {
    json!({ "rent_receiver": "broker", "fee_cents": null, "fee_percentage": "10.00", "fee_base": "rent",
        "transfer_day": 5 })
}

fn straight_to_the_landlord() -> Value {
    json!({ "rent_receiver": "landlord", "fee_cents": null, "fee_percentage": "10.00", "fee_base": "rent",
        "transfer_day": null })
}

impl Scene {
    async fn new(pool: &PgPool, management: Value) -> Self {
        let app = app_role_pool(pool).await;
        let router = router(app.clone());
        let ana = Person::ana(pool).await;
        let session = ana.sign_in(&router).await;
        let rental = rental_with_months(&router, &session, management).await;
        let (book, category) = business_book(&router, &session).await;
        dispatch_all(&app).await;
        Self {
            pool: pool.clone(),
            app,
            router,
            ana,
            session,
            rental,
            book,
            category,
        }
    }

    async fn month(&self) -> Value {
        let uri = format!("{}/months/2026-01", self.rental);
        let (status, month) = get_as(&self.router, &self.session, &uri).await;
        assert_eq!(status, 200, "{month}");
        month["data"].clone()
    }

    async fn send(&self, method: &str, path: &str, mut body: Value) -> Value {
        let month = self.month().await;
        body["rental_version"] = month["rental_version"].clone();
        body["month_version"] = month["version"].clone();
        body["action_id"] = json!(Uuid::now_v7());
        let uri = format!("{}/months/2026-01/{path}", self.rental);
        let (status, saved) = call(&self.router, &self.session, method, &uri, body).await;
        assert_eq!(status, 200, "{saved}");
        saved["data"].clone()
    }

    /// The id of what was recorded, after the finance knew of it.
    async fn record(&self, record: Value) -> Uuid {
        self.send("POST", "records", json!({ "record": record }))
            .await;
        dispatch_all(&self.app).await;
        sqlx::query_scalar(
            "SELECT id FROM properties.rental_month_records ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn receive(&self, amount_cents: i64, late_charges_cents: i64) -> Uuid {
        self.record(
            json!({ "kind": "receipt", "on": "2026-02-05", "amount_cents": amount_cents,
            "late_charges_cents": late_charges_cents }),
        )
        .await
    }

    async fn remove(&self, record: Uuid) {
        let month = self.month().await;
        let uri = format!(
            "{}/months/2026-01/records/{record}?rental_version={}&month_version={}",
            self.rental, month["rental_version"], month["version"]
        );
        let (status, saved) = call(&self.router, &self.session, "DELETE", &uri, Value::Null).await;
        assert_eq!(status, 200, "{saved}");
    }

    async fn change_amounts(&self, rent_cents: i64, fee_cents: i64) {
        let body = json!({ "rent_cents": rent_cents, "condominium_fee_cents": null,
            "property_tax_cents": null, "fee_cents": fee_cents, "confirms_excess": true });
        self.send("PUT", "amounts", body).await;
        dispatch_all(&self.app).await;
    }

    async fn list(&self, view: &str) -> Vec<Value> {
        let uri = format!("/api/finance/rental-fees?view={view}");
        let (status, body) = get_as(&self.router, &self.session, &uri).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            body["meta"]["total"],
            body["data"].as_array().unwrap().len()
        );
        body["data"].as_array().unwrap().clone()
    }

    /// The amounts of a view, the oldest first.
    async fn amounts(&self, view: &str) -> Vec<i64> {
        let mut found = self.list(view).await;
        found.sort_by_key(|fee| fee["id"].as_str().unwrap().to_string());
        let amounts = found.iter().map(|fee| fee["amount"].as_i64().unwrap());
        amounts.collect()
    }

    fn confirmation(&self, amount: i64) -> Value {
        json!({ "book": self.book, "category": self.category, "date": "2026-02-05", "amount": amount })
    }

    async fn confirm(&self, fee: &Value, body: Value) -> (u16, Value) {
        let uri = format!(
            "/api/finance/rental-fees/{}/confirmation",
            fee["id"].as_str().unwrap()
        );
        call(&self.router, &self.session, "POST", &uri, body).await
    }

    async fn answer(&self, fee: &Value, body: Value) -> (u16, Value) {
        let uri = format!(
            "/api/finance/rental-fees/{}/review",
            fee["id"].as_str().unwrap()
        );
        call(&self.router, &self.session, "PUT", &uri, body).await
    }

    async fn entries(&self) -> Vec<(String, i64)> {
        sqlx::query_as(
            "SELECT description, amount_cents FROM finance.entries WHERE deleted_at IS NULL ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// The only one, as a person removes it in the book.
    async fn remove_entry(&self) {
        let (id, version): (Uuid, i32) =
            sqlx::query_as("SELECT id, version FROM finance.entries WHERE deleted_at IS NULL")
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let book = self.book.as_str().unwrap();
        let uri = format!("/api/finance/books/{book}/entries/{id}?version={version}");
        let (status, removed) =
            call(&self.router, &self.session, "DELETE", &uri, Value::Null).await;
        assert_eq!(status, 200, "{removed}");
    }

    /// The event that met a confirmation waits 2 seconds, and then reads the fee and the month of now: here, at once.
    async fn retry_after_the_confirmation(&self) {
        let errors: Vec<String> = sqlx::query_scalar(
            "UPDATE kernel.outbox SET next_attempt_at = now() \
             WHERE processed_at IS NULL AND attempts > 0 RETURNING event_type || ': ' || last_error",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        for error in errors {
            assert_eq!(error, "rental.fee_changed: conflict: rental fee");
        }
        dispatch_all(&self.app).await;
    }

    async fn publish_again(&self, event_type: &str, times: usize) {
        let payloads: Vec<Value> = sqlx::query_scalar(
            "SELECT payload FROM kernel.outbox WHERE event_type LIKE 'rental.fee%'",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let mut conn = self.app.acquire().await.unwrap();
        for payload in payloads {
            for _ in 0..times {
                let event = OutboxEvent::new(self.ana.workspace_id, event_type, payload.clone());
                outbox::publish(&mut conn, &event).await.unwrap();
            }
        }
        drop(conn);
        dispatch_all(&self.app).await;
    }
}

/// The table of docs/product/rentals-monthly.md, 27.4.
#[sqlx::test(migrations = false)]
async fn only_the_fee_reaches_the_finance_and_the_rent_of_others_never_does(pool: PgPool) {
    let scene = Scene::new(&pool, through_the_broker()).await;
    let first = scene.receive(50_000, 0).await;
    scene.receive(79_032, 1_300).await;
    assert_eq!(scene.amounts("to_review").await, [5_000, 7_903]);
    assert_eq!(scene.month().await["earned_fee_cents"], 12_903);
    let landlord: Uuid = sqlx::query_scalar(
        "SELECT contact_id FROM properties.rental_parties WHERE role = 'landlord'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for record in [
        json!({ "kind": "deduction", "on": "2026-02-06", "amount_cents": 10_000, "reason": "repair" }),
        json!({ "kind": "transfer", "on": "2026-02-06", "amount_cents": 20_000, "contact_id": landlord }),
    ] {
        scene.record(record).await;
    }
    assert_eq!(scene.amounts("to_review").await, [5_000, 7_903]);

    let waiting = scene.list("to_review").await;
    let fee = waiting.iter().find(|fee| fee["amount"] == 7_903).unwrap();
    let mut shown = fee.clone();
    shown["id"] = Value::Null;
    let expected = json!({ "id": null, "status": "to_review", "kind": "administration",
        "property_code": "IM-0001", "month": "2026-01", "happened_on": "2026-02-05", "amount": 7_903,
        "confirmed_amount": null, "book": null, "entry_on": null, "reviewed_on": null });
    assert_eq!(shown, expected);
    let (status, confirmed) = scene.confirm(fee, scene.confirmation(7_903)).await;
    assert_eq!(status, 200, "{confirmed}");
    assert_eq!(confirmed["data"]["entry_on"], "2026-02-05");
    let text = "Taxa de administração, IM-0001, janeiro de 2026".to_string();
    assert_eq!(scene.entries().await, [(text, 7_903)]);

    // No event nor review has an amount before a person answers, and none has a person.
    let payloads: Vec<Value> =
        sqlx::query_scalar("SELECT payload FROM kernel.outbox WHERE event_type LIKE 'rental.fee%'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(payloads.len(), 2);
    for payload in payloads {
        let fields: Vec<&String> = payload.as_object().unwrap().keys().collect();
        assert_eq!(fields, ["property_id", "record_id", "rental_id"]);
    }

    scene.change_amounts(100_000, 10_000).await;
    let returned = json!({ "kind": "return", "on": "2026-02-07", "amount_cents": 29_032 });
    let returned = scene.record(returned).await;
    assert_eq!(scene.amounts("to_review").await, [5_000]);
    assert_eq!(scene.amounts("issues").await, [5_000]);
    assert_eq!(scene.month().await["earned_fee_cents"], 10_000);
    scene.remove(returned).await;
    scene.change_amounts(129_032, 12_903).await;
    // Worth what was confirmed again: nothing is pending any more.
    assert_eq!(scene.amounts("issues").await, [0_i64; 0]);
    scene.remove(first).await;
    dispatch_all(&scene.app).await;
    assert_eq!(scene.amounts("to_review").await, [0_i64; 0]);
    assert_eq!(scene.amounts("confirmed").await, [7_903]);
    assert_eq!(scene.entries().await.len(), 1);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_same_month_never_enters_twice(pool: PgPool) {
    let scene = Scene::new(&pool, through_the_broker()).await;
    let receipt = scene.receive(129_032, 0).await;
    scene.publish_again(RENTAL_FEE_RECORDED, 3).await;
    let waiting = scene.list("to_review").await;
    let [fee] = &waiting[..] else {
        panic!("{waiting:?}");
    };

    // Two windows, and a lost answer.
    let confirm = || scene.confirm(fee, scene.confirmation(12_903));
    let answers = futures_util::future::join_all((0..20).map(|_| confirm())).await;
    for (status, answer) in answers {
        assert!([200, 409].contains(&status), "{status} {answer}");
    }
    assert_eq!(confirm().await.0, 200);
    assert_eq!(scene.entries().await.len(), 1);
    scene.publish_again(RENTAL_FEE_RECORDED, 2).await;
    scene.publish_again(RENTAL_FEE_CHANGED, 2).await;
    assert_eq!(scene.amounts("confirmed").await, [12_903]);

    // The receipt was wrong: removed, and recorded again. It is another record of the same month.
    scene.remove(receipt).await;
    dispatch_all(&scene.app).await;
    let issue = scene.list("issues").await.remove(0);
    assert_eq!(
        [&issue["amount"], &issue["confirmed_amount"]],
        [&json!(0), &json!(12_903)]
    );
    assert_eq!(scene.entries().await.len(), 1, "the entry is not touched");
    scene.receive(129_032, 0).await;
    let again = scene.list("to_review").await.remove(0);
    let (status, refused) = scene.confirm(&again, scene.confirmation(12_903)).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    assert_eq!(scene.entries().await.len(), 1);

    // Said to be solved with the entry still in the book: that entry is asked about, or the month would enter twice.
    let resolved = json!({ "answer": "resolved", "amount": 0 });
    for _ in 0..2 {
        assert_eq!(scene.answer(&issue, resolved.clone()).await.0, 200);
    }
    let (status, asked) = scene.confirm(&again, scene.confirmation(12_903)).await;
    assert_eq!(
        (status, &asked["error"]["code"]),
        (409, &json!("similar_income"))
    );
    let entry: Uuid = sqlx::query_scalar("SELECT id FROM finance.entries")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(asked["error"]["similar_income"]["id"], json!(entry));
    assert_eq!(scene.entries().await.len(), 1);

    // "É esta taxa": the entry in the book is already the one of the new receipt.
    let seen = json!({ "answer": "already_recorded", "amount": 12_903 });
    let kept = scene.answer(&again, seen).await;
    assert_eq!((kept.0, &kept.1["data"]["book"]), (200, &Value::Null));
    assert_eq!(scene.amounts("issues").await, [0_i64; 0]);
    assert_eq!(scene.entries().await.len(), 1);
    scene.app.close().await;
}

/// The change of the month arrives in any instant of the confirmation: never an old amount without a pending issue.
#[sqlx::test(migrations = false)]
async fn a_confirmation_against_a_change_of_the_month_leaves_no_wrong_amount_in_silence(
    pool: PgPool,
) {
    let scene = Scene::new(&pool, through_the_broker()).await;
    let mut answers = Vec::new();
    for round in 0..20 {
        // Each side goes first in turn, from 1 ms to half a second ahead of the other.
        let ahead = Duration::from_millis(1 << (round / 2));
        let (before_confirming, before_removing) = match round % 2 {
            0 => (Duration::ZERO, ahead),
            _ => (ahead, Duration::ZERO),
        };
        let receipt = scene.receive(129_032, 0).await;
        let fee = scene.list("to_review").await.remove(0);
        let removal = async {
            tokio::time::sleep(before_removing).await;
            scene.remove(receipt).await;
            let consumers = dispatcher::Consumers::new(&scene.app);
            while dispatcher::dispatch_once(&scene.app, &consumers)
                .await
                .unwrap()
                > 0
            {}
        };
        let confirmation = async {
            tokio::time::sleep(before_confirming).await;
            scene.confirm(&fee, scene.confirmation(12_903)).await
        };
        let ((status, answer), ()) = tokio::join!(confirmation, removal);
        assert!([200, 409].contains(&status), "{status} {answer}");
        assert_ne!(answer["error"]["code"], "similar_income", "{answer}");
        answers.push(status);
        scene.retry_after_the_confirmation().await;
        assert_eq!(scene.amounts("to_review").await, [0_i64; 0]);
        let issues = scene.list("issues").await;
        assert_eq!(issues.len(), usize::from(status == 200));
        assert_eq!(scene.entries().await.len(), issues.len());
        for issue in issues {
            scene.remove_entry().await;
            let resolved = json!({ "answer": "resolved", "amount": 0 });
            assert_eq!(scene.answer(&issue, resolved).await.0, 200);
        }
    }
    assert!(
        answers.contains(&200) && answers.contains(&409),
        "both orders: {answers:?}"
    );
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn straight_to_the_landlord_only_what_the_broker_received_waits(pool: PgPool) {
    let scene = Scene::new(&pool, straight_to_the_landlord()).await;
    // The tenant paid the landlord: nothing came to the broker.
    scene.receive(129_032, 0).await;
    assert_eq!(scene.amounts("to_review").await, [0_i64; 0]);
    for (kind, amount) in [("administration", 12_903), ("brokerage", 60_000)] {
        scene
            .record(json!({ "kind": "fee", "on": "2026-02-08", "amount_cents": amount, "fee_kind": kind }))
            .await;
    }
    assert_eq!(scene.amounts("to_review").await, [12_903, 60_000]);
    let waiting = scene.list("to_review").await;
    let brokerage = waiting.iter().find(|fee| fee["kind"] == "brokerage");
    let brokerage = brokerage.unwrap();

    // The commission of the deal, 43 days away and with the same amount, may be the same money.
    let entry = json!({ "action_id": Uuid::now_v7(), "date": "2026-03-20", "amount": 60_000,
        "description": "Comissão da Lia", "category": scene.category, "status": "settled",
        "payment_method": "pix", "frequency": "once" });
    let uri = format!(
        "/api/finance/books/{}/entries",
        scene.book.as_str().unwrap()
    );
    let (status, made) = call(&scene.router, &scene.session, "POST", &uri, entry).await;
    assert_eq!(status, 201, "{made}");
    let (status, asked) = scene.confirm(brokerage, scene.confirmation(60_000)).await;
    assert_eq!(
        (status, &asked["error"]["code"]),
        (409, &json!("similar_income"))
    );
    assert_eq!(scene.entries().await.len(), 1);
    let mut other_money = scene.confirmation(60_000);
    other_money["similar_income_id"] = asked["error"]["similar_income"]["id"].clone();
    assert_eq!(scene.confirm(brokerage, other_money).await.0, 200);
    let texts: Vec<String> = scene
        .entries()
        .await
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert_eq!(
        texts,
        [
            "Comissão da Lia",
            "Comissão da locação, IM-0001, janeiro de 2026"
        ]
    );
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_brokerage_deducted_from_the_rent_has_a_review_of_its_own(pool: PgPool) {
    let scene = Scene::new(&pool, through_the_broker()).await;
    scene.receive(129_032, 0).await;
    let deduction = json!({ "kind": "deduction", "on": "2026-02-06", "amount_cents": 40_000,
        "reason": "brokerage" });
    let deduction = scene.record(deduction).await;
    assert_eq!(scene.amounts("to_review").await, [12_903, 40_000]);
    scene.remove(deduction).await;
    dispatch_all(&scene.app).await;
    // Nobody had answered: it leaves without a trace for the person.
    assert_eq!(scene.amounts("to_review").await, [12_903]);
    assert_eq!(scene.amounts("issues").await, [0_i64; 0]);
    scene.app.close().await;
}

#[sqlx::test(migrations = false)]
async fn with_the_switch_off_nothing_waits_and_what_was_confirmed_is_still_followed(pool: PgPool) {
    let mut scene = Scene::new(&pool, through_the_broker()).await;
    let on = scene.router.clone();
    let without = |rental_fees_enabled, rental_months_enabled| {
        let config = AuthConfig {
            rental_fees_enabled,
            rental_months_enabled,
            ..auth_config()
        };
        configured(&scene.app, config)
    };
    let (off, without_months) = (without(false, true), without(true, false));
    for router in [&off, &without_months] {
        let (_, me) = get_as(router, &scene.session, "/api/me").await;
        assert_eq!(me["data"]["rental_fees_enabled"], false);
        let uri = "/api/finance/rental-fees?view=to_review";
        assert_eq!(get_as(router, &scene.session, uri).await.0, 404);
        for (method, path) in [("POST", "confirmation"), ("PUT", "review")] {
            let uri = format!("/api/finance/rental-fees/{}/{path}", Uuid::now_v7());
            let sent = call(router, &scene.session, method, &uri, json!({})).await;
            assert_eq!(sent.0, 404, "{}", sent.1);
        }
    }
    scene.router = off.clone();
    let typed_by_hand = scene.receive(50_000, 0).await;
    scene.router = on.clone();
    assert_eq!(scene.amounts("to_review").await, [0_i64; 0]);
    let reviewed = scene.receive(79_032, 0).await;
    let fee = scene.list("to_review").await.remove(0);
    let confirmed = scene.confirm(&fee, scene.confirmation(7_903)).await;
    assert_eq!(confirmed.0, 200, "{}", confirmed.1);

    scene.router = off;
    scene.remove(typed_by_hand).await;
    scene.remove(reviewed).await;
    dispatch_all(&scene.app).await;
    scene.router = on;
    assert_eq!(scene.amounts("to_review").await, [0_i64; 0]);
    assert_eq!(scene.amounts("issues").await, [0]);
    scene.app.close().await;
}

/// One sees the rental and not the finance, the other the finance and not the rental.
#[sqlx::test(migrations = false)]
async fn each_person_sees_only_their_side(pool: PgPool) {
    let scene = Scene::new(&pool, through_the_broker()).await;
    let bia = Person::bia(&pool, "broker").await;
    let months = format!("{}/months/2026-01", scene.rental);
    let fees = "/api/finance/rental-fees?view=to_review";
    let record = json!({ "kind": "receipt", "on": "2026-02-05", "amount_cents": 50_000 });
    takes_the_role(&pool, &bia, &scene.ana, "broker").await;
    let session = bia.sign_in(&scene.router).await;
    let month = scene.month().await;
    let body = json!({ "action_id": Uuid::now_v7(), "record": record,
        "rental_version": month["rental_version"], "month_version": month["version"] });
    let uri = format!("{months}/records");
    let (status, saved) = call(&scene.router, &session, "POST", &uri, body).await;
    assert_eq!(status, 200, "{saved}");
    let told = saved.to_string();
    assert!(
        !told.contains("review") && !told.contains("finance"),
        "{told}"
    );
    dispatch_all(&scene.app).await;
    assert_eq!(get_as(&scene.router, &session, fees).await.0, 403);
    let fee = scene.list("to_review").await.remove(0);
    let review = format!(
        "/api/finance/rental-fees/{}/review",
        fee["id"].as_str().unwrap()
    );
    let discard = json!({ "answer": "discarded" });
    let refused = call(&scene.router, &session, "PUT", &review, discard.clone()).await;
    assert_eq!(refused.0, 403);

    takes_the_role(&pool, &bia, &scene.ana, "finance").await;
    // No company book yet.
    assert_eq!(get_as(&scene.router, &session, fees).await.0, 403);
    let member: Uuid = sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(bia.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    give_access(&pool, scene.ana.workspace_id, &scene.book, member).await;
    assert_eq!(get_as(&scene.router, &session, &months).await.0, 403);
    let (status, listed) = get_as(&scene.router, &session, fees).await;
    assert_eq!(status, 200, "{listed}");
    let told = listed.to_string();
    for hidden in ["Rui", "Lia", ":50000", ":250000", &scene.rental] {
        assert!(!told.contains(hidden), "{hidden} {told}");
    }

    // Another account, with everything open there.
    let caio = Person::insert(
        &pool,
        "caio@example.com",
        "+5562900000004",
        "39053344705",
        "owner",
    )
    .await;
    let of_caio = caio.sign_in(&scene.router).await;
    let (status, listed) = get_as(&scene.router, &of_caio, fees).await;
    assert_eq!((status.as_u16(), &listed["data"]), (200, &json!([])));
    let sent = call(&scene.router, &of_caio, "PUT", &review, discard).await;
    assert_eq!(sent.0, 404);
    let ids: Vec<Uuid> = sqlx::query_scalar("SELECT record_id FROM finance.rental_fees")
        .fetch_all(&pool)
        .await
        .unwrap();
    for (account, expected) in [(scene.ana.workspace_id, 1), (caio.workspace_id, 0)] {
        let found = ::properties::rental_fees(&scene.app, account, &ids).await;
        assert_eq!(found.unwrap().len(), expected);
    }
    scene.app.close().await;
}

/// It has no months of rentals, so nothing of this leaves with a broker nor arrives with a property.
#[sqlx::test(migrations = false)]
async fn an_agency_has_no_fees_of_rentals(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let (_, [owner, _, _]) = agency(&pool).await;
    let config = AuthConfig {
        agency_properties_enabled: true,
        ..auth_config()
    };
    let router = configured(&pool, config);
    let session = owner.sign_in(&router).await;
    let uri = "/api/finance/rental-fees?view=to_review";
    assert_eq!(get_as(&router, &session, uri).await.0, 404);
    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert_eq!(me["data"]["rental_fees_enabled"], false);
}

/// The months stay as today and the finance goes back. 1 was confirmed before the backup and did not change; 2 was
/// confirmed before it, and its receipt was removed later; 3 was recorded and confirmed after it; 4 was still in the
/// queue.
#[sqlx::test(migrations = false)]
async fn coming_back_from_a_backup_never_doubles_an_entry_nor_loses_a_fee(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let category = "INSERT INTO finance.categories (id, workspace_id, book_id, entry_group, name, version) \
             VALUES (id('ca', 1), id('a', 1), id('o', 1), 'income', 'Taxas', 1);";
    let confirmed = |numbers: &str| {
        format!(
            "INSERT INTO finance.rental_fees (id, workspace_id, record_id, rental_id, property_id, status, book_id, \
                 amount_cents, reviewed_at, version) \
             SELECT id('rf', n), id('a', 1), id('rr', n), id('rl', n), id('rp', n), 'confirmed', id('o', 1), 5000, now(), 3 \
               FROM unnest(ARRAY[{numbers}]) n; \
             INSERT INTO finance.entries (id, workspace_id, book_id, entry_date, description, category_id, entry_group, \
                 payment_method, amount_cents, status, frequency, origin, origin_id, version) \
             SELECT id('re', n), id('a', 1), id('o', 1), '2026-02-05', 'Taxa de administração', id('ca', 1), 'income', \
                 'other', 5000, 'settled', 'once', 'rental_fee', id('rf', n), 1 FROM unnest(ARRAY[{numbers}]) n"
        )
    };
    let backup = include_str!("restore/backup.sql");
    run(&pool, backup).await;
    run(&pool, category).await;
    run(&pool, &confirmed("1, 2, 3")).await;
    run(
        &pool,
        "UPDATE finance.rental_fees SET status = 'issue' WHERE id = id('rf', 2)",
    )
    .await;
    run(
        &pool,
        "INSERT INTO kernel.outbox (id, workspace_id, event_type, payload, occurred_at) \
         SELECT id('ev', 4), id('a', 1), 'rental.fee_recorded', \
             jsonb_build_object('record_id', id('rr', 4), 'rental_id', id('rl', 4), 'property_id', id('rp', 4)), now()",
    )
    .await;

    for has_the_table in [true, false] {
        let (name, restored) = empty_database(&pool).await;
        migrate(&restored).await.unwrap();
        run(&restored, backup).await;
        run(&restored, category).await;
        run(&restored, &confirmed("1, 2")).await;
        if !has_the_table {
            run(&restored, "DROP TABLE finance.rental_fees").await;
        }
        keep_from(&pool, &restored).await;
        let mut asked: Vec<String> = sqlx::query_scalar(
            "SELECT payload->>'record_id' FROM kernel.outbox \
             WHERE event_type = 'rental.fee_recorded' AND processed_at IS NULL",
        )
        .fetch_all(&restored)
        .await
        .unwrap();
        asked.sort();
        let mut expected: Vec<String> =
            sqlx::query_scalar("SELECT id('rr', n)::text FROM generate_series(1, 4) n")
                .fetch_all(&pool)
                .await
                .unwrap();
        expected.sort();
        assert_eq!(asked, expected, "with the table: {has_the_table}");
        if has_the_table {
            // What each record is worth today, as the rentals would say.
            let worth = "SELECT id('rr', n), CASE n WHEN 2 THEN 0 ELSE 5000 END::bigint FROM generate_series(1, 4) n";
            let worth: Vec<(Uuid, i64)> = sqlx::query_as(worth).fetch_all(&pool).await.unwrap();
            let consumer =
                finance::RentalFeeConsumer::new(restored.clone(), Arc::new(Worth(worth)));
            let events: Vec<OutboxEvent> = sqlx::query_as(
                "SELECT id, workspace_id, event_type, payload, occurred_at FROM kernel.outbox \
                 WHERE event_type = 'rental.fee_recorded' AND processed_at IS NULL",
            )
            .fetch_all(&restored)
            .await
            .unwrap();
            for event in events {
                consumer.handle(&event).await.unwrap();
            }
            let states: Vec<(i32, String)> = sqlx::query_as(
                "SELECT n, f.status FROM finance.rental_fees f JOIN generate_series(1, 4) n \
                 ON f.record_id = id('rr', n) ORDER BY n",
            )
            .fetch_all(&restored)
            .await
            .unwrap();
            let state = |number, status: &str| (number, status.to_string());
            assert_eq!(
                states,
                [
                    state(1, "confirmed"),
                    state(2, "issue"),
                    state(3, "to_review"),
                    state(4, "to_review"),
                ]
            );
            let entries: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM finance.entries WHERE origin = 'rental_fee'",
            )
            .fetch_one(&restored)
            .await
            .unwrap();
            assert_eq!(entries, 2);
        }
        restored.close().await;
        run(&pool, &format!("DROP DATABASE {name}")).await;
    }
}

/// Only one side goes back, with the real months: first the finance, then the receipt.
#[sqlx::test(migrations = false)]
async fn with_one_side_of_a_backup_back_the_fee_is_asked_again_and_the_entry_never_doubles(
    pool: PgPool,
) {
    let scene = Scene::new(&pool, through_the_broker()).await;
    let receipt = scene.receive(129_032, 0).await;
    let fee = scene.list("to_review").await.remove(0);
    let answer = scene.confirm(&fee, scene.confirmation(12_903)).await;
    assert_eq!(answer.0, 200, "{}", answer.1);

    // The backup is from before the receipt, for the finance: neither the review, nor the entry, nor who confirmed.
    for lost in [
        "DELETE FROM finance.entries WHERE origin = 'rental_fee'",
        "DELETE FROM finance.actions WHERE operation = 'rental_fee.confirm'",
        "DELETE FROM finance.rental_fees",
    ] {
        run(&pool, lost).await;
    }
    scene.publish_again(RENTAL_FEE_RECORDED, 2).await;
    assert_eq!(scene.amounts("to_review").await, [12_903]);
    assert_eq!(scene.entries().await.len(), 0);
    let fee = scene.list("to_review").await.remove(0);
    let answer = scene.confirm(&fee, scene.confirmation(12_903)).await;
    assert_eq!(answer.0, 200, "{}", answer.1);

    // Now the months are the ones of before the receipt, and the finance stays.
    sqlx::query("DELETE FROM properties.rental_month_records WHERE id = $1")
        .bind(receipt)
        .execute(&pool)
        .await
        .unwrap();
    scene.publish_again(RENTAL_FEE_RECORDED, 2).await;
    assert_eq!(scene.amounts("to_review").await, [0_i64; 0]);
    let issue = scene.list("issues").await.remove(0);
    assert_eq!(
        [&issue["amount"], &issue["confirmed_amount"]],
        [&json!(0), &json!(12_903)]
    );
    assert_eq!(scene.entries().await.len(), 1);
    scene.app.close().await;
}

struct Worth(Vec<(Uuid, i64)>);

#[async_trait::async_trait]
impl finance::RentalFeeDirectory for Worth {
    async fn earned(
        &self,
        _: Uuid,
        record_ids: &[Uuid],
    ) -> Result<Vec<finance::EarnedFee>, UseCaseError> {
        let asked = self.0.iter().filter(|(id, _)| record_ids.contains(id));
        Ok(asked
            .map(|(id, amount_cents)| finance::EarnedFee {
                record_id: *id,
                kind: finance::RentalFeeKind::Administration,
                property_code: "IM-0001".into(),
                month: time::macros::date!(2026 - 01 - 01),
                happened_on: time::macros::date!(2026 - 02 - 05),
                amount_cents: *amount_cents,
            })
            .collect())
    }
}
