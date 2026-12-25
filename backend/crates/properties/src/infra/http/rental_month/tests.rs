use serde_json::{Value, json};
use shared_kernel::clock;
use sqlx::PgPool;

use super::*;
use crate::enterprise::value_objects::rental_math::plus_months;
use crate::infra::http::rental::tests::{Scene, WHOLE};

fn month_in(months: i32) -> RentalMonth {
    let today = clock::business_date(clock::now());
    RentalMonth::of(plus_months(RentalMonth::of(today).first_day(), months))
}

struct Months {
    scene: Scene,
    id: Uuid,
    landlord: String,
    uri: String,
}

impl Months {
    /// A rental that started two months ago, due on day 1.
    async fn new(pool: &PgPool, changes: Value) -> Self {
        let scene = Scene::new(pool).await;
        let mut terms = json!({ "starts_on": month_in(-2).first_day().to_string(), "due_day": 1,
            "management": { "rent_receiver": "broker", "fee_cents": null,
                "fee_percentage": "10.00", "fee_base": "rent", "transfer_day": 5 } });
        let changes = changes.as_object().unwrap().clone();
        terms.as_object_mut().unwrap().extend(changes);
        let saved = scene.registered(terms).await;
        let id = saved["id"].as_str().unwrap();
        Self {
            uri: format!("{}/rentals/{id}", scene.flat),
            id: id.parse().unwrap(),
            landlord: saved["landlords"][0]["contact_id"].as_str().unwrap().into(),
            scene,
        }
    }

    async fn get(&self, path: &str) -> Value {
        let uri = format!("{}/{path}", self.uri);
        self.scene.read(&self.scene.owner, &uri).await["data"].clone()
    }

    async fn set(&self, version: i64, first: i32, charged: &str) -> (u16, Value) {
        let body = json!({ "rental_version": version, "charged_month": charged,
            "first_month": month_in(first).to_string() });
        let uri = format!("{}/month-control", self.uri);
        self.scene.call("PUT", &uri, body).await
    }

    async fn run(&self, sql: &'static str) {
        sqlx::query(sql)
            .bind(self.scene.owner.workspace_id())
            .bind(self.id)
            .execute(&self.scene.api.pool)
            .await
            .unwrap();
    }

    /// As the first record will: the month with what the contract gives.
    async fn store(&self, month: RentalMonth) {
        sqlx::query(
            "INSERT INTO properties.rental_months (workspace_id, rental_id, month, rent_cents, \
             fee_cents, contract_rent_cents, contract_fee_cents, rent_receiver, due_on, \
             transfer_day, created_at) \
             VALUES ($1, $2, $3, 250000, 25000, 250000, 25000, 'broker', $3, 5, now())",
        )
        .bind(self.scene.owner.workspace_id())
        .bind(self.id)
        .bind(month.first_day())
        .execute(&self.scene.api.pool)
        .await
        .unwrap();
    }

    async fn record(
        &self,
        month: RentalMonth,
        (kind, reason): (&str, Option<&str>),
        amount_cents: i64,
        contact_id: Option<Uuid>,
    ) {
        sqlx::query(
            "INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, \
             action_id, kind, reason, happened_on, amount_cents, contact_id, \
             recorded_by_member_id, created_at) \
             VALUES ($1, $2, $3, $4, $1, $5, $6, $4, $7, $8, $1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(self.scene.owner.workspace_id())
        .bind(self.id)
        .bind(month.first_day())
        .bind(kind)
        .bind(reason)
        .bind(amount_cents)
        .bind(contact_id)
        .execute(&self.scene.api.pool)
        .await
        .unwrap();
    }
}

fn why(answer: &(u16, Value)) -> (u16, Option<&str>, Option<&str>) {
    let error = &answer.1["error"];
    let what = error["field"].as_str().or(error["code"].as_str());
    (answer.0, what, error["reason"].as_str())
}

#[sqlx::test(migrations = false)]
async fn turning_the_months_on_shows_the_ones_of_the_contract(pool: PgPool) {
    let months = Months::new(&pool, json!({})).await;
    let first = format!("months/{}", month_in(-2));
    let before = months.get("month-control").await;
    assert_eq!(before["is_on"], false);
    assert_eq!(before["first_month"], month_in(0).to_string());
    assert_eq!(before["earliest_month"], month_in(-2).to_string());
    assert_eq!(before["latest_month"], month_in(1).to_string());
    assert_eq!(before["charged_month"], Value::Null);
    assert_eq!(months.get("months").await, json!([]));
    let uri = format!("{}/{first}", months.uri);
    let owner = &months.scene.owner;
    assert_eq!(
        months.scene.api.call(owner, "GET", &uri, vec![]).await.0,
        404
    );

    // At the same instant, from the same page: only one is saved.
    let turn_on = || months.set(1, -2, "current");
    let (one, other) = tokio::join!(turn_on(), turn_on());
    let (saved, refused) = if one.0 == 200 {
        (one, other)
    } else {
        (other, one)
    };
    assert_eq!(saved.0, 200, "{}", saved.1);
    assert_eq!(
        why(&refused),
        (409, Some("conflict"), Some("month_changed"))
    );
    assert_eq!(saved.1["data"]["is_on"], true);
    assert_eq!(saved.1["data"]["rental_version"], 2);
    assert_eq!(saved.1["data"]["first_month"], month_in(-2).to_string());
    assert_eq!(saved.1["data"]["is_charged_month_fixed"], false);

    let listed = months.get("months").await;
    let shown: Vec<_> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|month| {
            (
                month["month"].as_str().unwrap(),
                month["situation"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(shown.len(), 4);
    assert_eq!(shown[0], (month_in(1).to_string().as_str(), "due"));
    assert_eq!(shown[3], (month_in(-2).to_string().as_str(), "late"));
    let page = months.get("months?page=2&per_page=3").await;
    assert_eq!(page, json!([listed[3]]));

    let month = months.get(&first).await;
    assert_eq!(month["version"], 0);
    assert_eq!(month["total_cents"], 250_000);
    assert_eq!(month["contract_fee_cents"], 25_000);
    assert_eq!(month["by_contract"], Value::Null);
    assert_eq!(month["parts"], json!([]));
    let landlord = &month["landlords"][0];
    assert_eq!(landlord["contact_id"], months.landlord.as_str());
    assert_eq!(landlord["is_landlord"], true);
    for other in [month_in(-3), month_in(2)] {
        let uri = format!("{}/months/{other}", months.uri);
        assert_eq!(
            months.scene.api.call(owner, "GET", &uri, vec![]).await.0,
            404
        );
    }

    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%months_turned_on%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}

#[sqlx::test(migrations = false)]
async fn a_record_holds_the_month_that_is_charged_and_its_history_the_first_one(pool: PgPool) {
    let months = Months::new(&pool, json!({ "brokerage_cents": 100_000 })).await;
    assert_eq!(months.set(1, -2, "current").await.0, 200);
    let kept = month_in(-1);
    let scene = &months.scene;
    let left = scene
        .api
        .owners
        .add(scene.owner.workspace_id(), "Caio Antigo");
    let landlord = months.landlord.parse().unwrap();
    months.store(kept).await;
    months.record(kept, ("receipt", None), 250_000, None).await;
    months
        .record(kept, ("deduction", Some("brokerage")), 40_000, None)
        .await;
    months
        .record(kept, ("transfer", None), 100_000, Some(landlord))
        .await;
    months
        .record(kept, ("transfer", None), 50_000, Some(left))
        .await;

    let month = months.get(&format!("months/{kept}")).await;
    assert_eq!(month["situation"], "paid");
    assert_eq!(month["earned_fee_cents"], 25_000);
    assert_eq!(month["to_transfer_cents"], 35_000);
    assert_eq!(
        month["brokerage"],
        json!({ "missing_cents": 60_000, "fits_cents": 35_000 })
    );
    let mut received: Vec<_> = month["landlords"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            (
                one["is_landlord"].as_bool(),
                one["transferred_cents"].as_i64(),
            )
        })
        .collect();
    received.sort_unstable();
    assert_eq!(
        received,
        [(Some(false), Some(50_000)), (Some(true), Some(100_000))]
    );
    let control = months.get("month-control").await;
    assert_eq!(control["brokerage_missing_cents"], 60_000);
    assert_eq!(control["is_charged_month_fixed"], true);
    assert_eq!(control["latest_month"], kept.to_string());

    let moved = months.set(2, -2, "previous").await;
    assert_eq!(why(&moved), (409, Some("refused"), Some("has_records")));
    let hidden = months.set(2, 0, "current").await;
    assert_eq!(why(&hidden), (422, Some("first_month"), None));
    // Neither moved the version, and what is not fixed still changes.
    assert_eq!(months.set(2, -1, "current").await.0, 200);

    months
        .run(
            "UPDATE properties.rental_month_records SET removed_at = now(), contact_id = NULL, \
             removed_by_member_id = id WHERE workspace_id = $1 AND rental_id = $2",
        )
        .await;
    let moved = months.set(3, -1, "previous").await;
    assert_eq!(moved.0, 200, "{}", moved.1);
    let month = months.get(&format!("months/{kept}")).await;
    assert_eq!(month["due_on"], month_in(0).first_day().to_string());
    assert_eq!(month["version"], 2);
    assert_eq!(month["total_cents"], 250_000);
    assert_eq!(month["received_cents"], 0);
}

#[sqlx::test(migrations = false)]
async fn nothing_is_turned_on_for_another_account_or_after_an_erasure(pool: PgPool) {
    let months = Months::new(&pool, json!({})).await;
    let api = &months.scene.api;
    let stranger = api.person(Uuid::now_v7(), &WHOLE);
    let body = json!({ "rental_version": 1, "charged_month": "current",
        "first_month": month_in(0).to_string() });
    for (method, path) in [
        ("GET", "month-control".to_string()),
        ("PUT", "month-control".to_string()),
        ("GET", "months".to_string()),
        ("GET", format!("months/{}", month_in(0))),
    ] {
        let uri = format!("{}/{path}", months.uri);
        let refused = api.json(&stranger, method, &uri, body.clone()).await;
        assert_eq!(refused.0, 404, "{method} {path}");
    }
    months
        .run(
            "UPDATE properties.rentals SET anonymized_parties = 1 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    let refused = months.set(1, 0, "current").await;
    assert_eq!(why(&refused), (409, Some("refused"), Some("person_erased")));
    assert_eq!(months.get("month-control").await["can_change"], false);
}

#[sqlx::test(migrations = false)]
async fn a_rental_that_the_person_does_not_manage_has_no_months(pool: PgPool) {
    let months = Months::new(&pool, json!({ "management": null })).await;
    let control = months.get("month-control").await;
    assert_eq!(
        (&control["is_managed"], &control["can_change"]),
        (&json!(false), &json!(false))
    );
    let refused = months.set(1, 0, "current").await;
    assert_eq!(why(&refused), (409, Some("refused"), None));
}

impl Months {
    async fn on(pool: &PgPool) -> Self {
        let months = Self::new(pool, json!({})).await;
        assert_eq!(months.set(1, -2, "current").await.0, 200);
        months
    }

    /// Two is the version of the rental after the control.
    async fn send(
        &self,
        (method, path): (&str, &str),
        month_version: i64,
        body: Value,
    ) -> (u16, Value) {
        let mut all = json!({ "action_id": Uuid::now_v7(), "rental_version": 2,
            "month_version": month_version });
        let body = body.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(body);
        let uri = format!("{}/months/{path}", self.uri);
        self.scene.call(method, &uri, all).await
    }

    async fn add(&self, month: RentalMonth, version: i64, record: Value) -> (u16, Value) {
        let mut record = record;
        record["on"] = clock::business_date(clock::now()).to_string().into();
        let path = format!("{month}/records");
        self.send(("POST", &path), version, json!({ "record": record }))
            .await
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.scene.api.pool)
            .await
            .unwrap()
    }
}

const RECORDS: &str = "SELECT count(*) FROM properties.rental_month_records";

#[sqlx::test(migrations = false)]
async fn a_month_goes_from_open_to_paid_in_excess_and_back(pool: PgPool) {
    let months = Months::on(&pool).await;
    let month = month_in(-1);
    let paid = months
        .add(
            month,
            0,
            json!({ "kind": "receipt", "amount_cents": 250_000 }),
        )
        .await;
    assert_eq!(paid.0, 200, "{}", paid.1);
    let shown = &paid.1["data"];
    assert_eq!(
        (&shown["situation"], &shown["version"]),
        (&json!("paid"), &json!(1))
    );
    assert_eq!(shown["rental_version"], 2);
    assert_eq!(
        shown["actions"],
        json!([
            "receipt",
            "transfer",
            "deduction",
            "change_amounts",
            "remove_record"
        ])
    );

    let amounts = json!({ "rent_cents": 240_000, "condominium_fee_cents": null,
        "property_tax_cents": null, "fee_cents": 24_000 });
    let path = format!("{month}/amounts");
    let asked = months.send(("PUT", &path), 1, amounts.clone()).await;
    assert_eq!(why(&asked), (422, Some("confirms_excess"), None));
    let mut confirmed = amounts;
    confirmed["confirms_excess"] = true.into();
    confirmed["action_id"] = json!(Uuid::now_v7());
    // The first one, and repeated from the old page and from the new one.
    for version in [1, 1, 2] {
        let changed = months
            .send(("PUT", &path), version, confirmed.clone())
            .await;
        assert_eq!(changed.1["data"]["excess_cents"], 10_000, "{}", changed.1);
        assert_eq!(changed.1["data"]["version"], 2);
    }
    let back = json!({ "kind": "return", "amount_cents": 10_000 });
    let returned = months.add(month, 2, back).await;
    assert_eq!(returned.1["data"]["excess_cents"], 0, "{}", returned.1);

    let changes = format!("months/{month}/changes");
    let lines = months.get(&changes).await;
    let kinds: Vec<_> = lines
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["content"]["type"].as_str(),
                line["content"]["kind"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (Some("record"), Some("return")),
            (Some("amounts_changed"), None),
            (Some("record"), Some("receipt")),
        ]
    );
    assert_eq!(lines[1]["content"]["before"]["rent_cents"], 250_000);
    assert_eq!(lines[1]["content"]["after"]["rent_cents"], 240_000);
    assert!(lines[0]["changed_by"]["name"].is_string());
    let page = months.get(&format!("{changes}?page=2&per_page=2")).await;
    assert_eq!(page, json!([lines[2]]));

    let removal = |line: &Value, version: i64| {
        let id = line["id"].as_str().unwrap();
        format!(
            "{}/months/{month}/records/{id}?rental_version=2&month_version={version}",
            months.uri
        )
    };
    let refused = months
        .scene
        .call("DELETE", &removal(&lines[2], 3), Value::Null)
        .await;
    assert_eq!(
        why(&refused),
        (409, Some("refused"), Some("receipt_returned"))
    );
    // The second time from a page that is old by now.
    for _ in 0..2 {
        let removed = months
            .scene
            .call("DELETE", &removal(&lines[0], 3), Value::Null)
            .await;
        assert_eq!(removed.0, 200, "{}", removed.1);
        assert_eq!(removed.1["data"]["version"], 4);
        assert_eq!(removed.1["data"]["excess_cents"], 10_000);
    }
    assert_eq!(months.get(&changes).await[0]["content"]["is_removed"], true);
}

#[sqlx::test(migrations = false)]
async fn the_same_action_is_recorded_once_and_two_receipts_never_pass_the_month(pool: PgPool) {
    let months = Months::on(&pool).await;
    let month = month_in(-1);
    let record = json!({ "kind": "receipt", "amount_cents": 150_000,
        "on": month.first_day().to_string() });
    let action = json!({ "action_id": Uuid::now_v7(), "record": record });
    let path = format!("{month}/records");
    let send = || months.send(("POST", &path), 0, action.clone());
    let (one, other, late) = tokio::join!(send(), send(), send());
    for answer in [one, other, late, send().await] {
        assert_eq!(answer.0, 200, "{}", answer.1);
        assert_eq!(answer.1["data"]["received_cents"], 150_000);
    }
    assert_eq!(months.count(RECORDS).await, 1);
    // Also when the page read the month again before repeating it.
    let again = months.send(("POST", &path), 1, action.clone()).await;
    assert_eq!(again.1["data"]["version"], 1, "{}", again.1);
    assert_eq!(months.count(RECORDS).await, 1);
    // It is of that month and kind only.
    let elsewhere = format!("{}/records", month_in(0));
    let refused = months.send(("POST", &elsewhere), 0, action.clone()).await;
    assert_eq!(refused.0, 404);
    let mut other_kind = action;
    other_kind["record"]["kind"] = "return".into();
    let refused = months.send(("POST", &path), 1, other_kind).await;
    assert_eq!(refused.0, 404);

    let rest = || {
        months.add(
            month,
            1,
            json!({ "kind": "receipt", "amount_cents": 100_000 }),
        )
    };
    let (one, other) = tokio::join!(rest(), rest());
    let mut answers = [why(&one), why(&other)];
    answers.sort_unstable();
    assert_eq!(answers[0].0, 200);
    assert_eq!(answers[1], (409, Some("conflict"), Some("month_changed")));
    assert_eq!(months.count(RECORDS).await, 2);
}

#[sqlx::test(migrations = false)]
async fn only_a_month_that_exists_of_a_rental_that_takes_records_is_stored(pool: PgPool) {
    let months = Months::new(&pool, json!({})).await;
    let receipt = json!({ "kind": "receipt", "amount_cents": 1 });
    let path = format!("{}/records", month_in(0));
    let body = json!({ "rental_version": 1, "record": { "kind": "receipt", "amount_cents": 1,
        "on": month_in(0).first_day().to_string() } });
    let off = months.send(("POST", &path), 0, body).await;
    assert_eq!(why(&off), (409, Some("refused"), None));
    assert_eq!(months.set(1, -2, "current").await.0, 200);

    for month in [month_in(-3), month_in(2), month_in(900)] {
        let refused = months.add(month, 0, receipt.clone()).await;
        assert_eq!(refused.0, 404, "{month}");
        let path = format!("{month}/dismissal");
        let refused = months.send(("POST", &path), 0, json!({})).await;
        assert_eq!(refused.0, 404, "{month}");
    }
    let old_page = months.add(month_in(0), 1, receipt.clone()).await;
    assert_eq!(
        why(&old_page),
        (409, Some("conflict"), Some("month_changed"))
    );

    let stranger = months.scene.api.person(Uuid::now_v7(), &WHOLE);
    let uri = format!("{}/months/{path}", months.uri);
    let body = json!({ "action_id": Uuid::now_v7(), "rental_version": 2, "month_version": 0,
        "record": { "kind": "receipt", "amount_cents": 1, "on": "2026-01-01" } });
    let refused = months.scene.api.json(&stranger, "POST", &uri, body).await;
    assert_eq!(refused.0, 404);

    months
        .run(
            "UPDATE properties.rentals SET anonymized_parties = 1 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    let refused = months.add(month_in(0), 0, receipt).await;
    assert_eq!(why(&refused), (409, Some("refused"), Some("person_erased")));
    let month = months.get(&format!("months/{}", month_in(0))).await;
    assert_eq!(month["actions"], json!([]));
    let stored = "SELECT count(*) FROM properties.rental_months";
    assert_eq!(months.count(stored).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_month_is_dismissed_once_and_owed_again(pool: PgPool) {
    let months = Months::on(&pool).await;
    let path = format!("{}/dismissal", month_in(-1));
    for _ in 0..2 {
        let dismissed = months.send(("POST", &path), 0, json!({})).await;
        let shown = &dismissed.1["data"];
        assert_eq!(shown["situation"], "dismissed", "{}", dismissed.1);
        assert_eq!(
            (&shown["version"], &shown["missing_cents"]),
            (&json!(1), &json!(0))
        );
    }
    let receipt = json!({ "kind": "receipt", "amount_cents": 1 });
    let refused = months.add(month_in(-1), 1, receipt).await;
    assert_eq!(why(&refused), (409, Some("refused"), None));
    let undo = format!("{path}?rental_version=2&month_version=1");
    for _ in 0..2 {
        let undone = months.send(("DELETE", &undo), 1, json!({})).await;
        assert_eq!(undone.1["data"]["situation"], "late", "{}", undone.1);
        assert_eq!(undone.1["data"]["version"], 2);
    }
    let changes = "SELECT count(*) FROM properties.rental_month_events";
    assert_eq!(months.count(changes).await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_transfer_has_a_landlord_of_now_who_never_changes(pool: PgPool) {
    let months = Months::on(&pool).await;
    let month = month_in(-1);
    let paid = json!({ "kind": "receipt", "amount_cents": 250_000 });
    assert_eq!(months.add(month, 0, paid).await.0, 200);
    let transfer = json!({ "kind": "transfer", "amount_cents": 225_000 });
    let to_nobody = months.add(month, 1, transfer).await;
    assert_eq!(to_nobody.0, 422);
    let workspace_id = months.scene.owner.workspace_id();
    let stranger = months.scene.api.owners.add(workspace_id, "Caio Alheio");
    let to = |id: String| {
        json!({ "kind": "transfer", "amount_cents": 225_000, "contact_id": id,
            "on": month.first_day().to_string() })
    };
    let refused = months.add(month, 1, to(stranger.to_string())).await;
    assert_eq!(why(&refused), (422, Some("contact_id"), None));

    let action_id = Uuid::now_v7();
    let path = format!("{month}/records");
    // Repeating it with another person changes nothing.
    for id in [months.landlord.clone(), stranger.to_string()] {
        let body = json!({ "action_id": action_id, "record": to(id) });
        let answer = months.send(("POST", &path), 1, body).await;
        assert_eq!(answer.0, 200, "{}", answer.1);
        assert_eq!(answer.1["data"]["transferred_cents"], 225_000);
    }
    let kept: Vec<Uuid> = sqlx::query_scalar(
        "SELECT contact_id FROM properties.rental_month_records WHERE contact_id IS NOT NULL",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kept, [months.landlord.parse::<Uuid>().unwrap()]);

    let changes = format!("months/{month}/changes");
    let line = months.get(&changes).await[0].clone();
    assert!(line["content"]["landlord_name"].is_string());
    let id = line["id"].as_str().unwrap();
    let path = format!("{month}/records/{id}?rental_version=2&month_version=2");
    let removed = months.send(("DELETE", &path), 2, json!({})).await;
    assert_eq!(
        removed.1["data"]["to_transfer_cents"], 225_000,
        "{}",
        removed.1
    );
    let line = months.get(&changes).await[0].clone();
    assert_eq!(line["content"]["landlord_name"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_rental_with_a_payment_is_not_removed_and_one_without_takes_its_months(pool: PgPool) {
    let months = Months::on(&pool).await;
    let month = month_in(-1);
    let paid = json!({ "kind": "receipt", "amount_cents": 250_000 });
    assert_eq!(months.add(month, 0, paid).await.0, 200);
    let uri = format!("{}?version=2", months.uri);
    let refused = months.scene.call("DELETE", &uri, Value::Null).await;
    assert_eq!(why(&refused), (409, Some("refused"), None));
    let message = refused.1["error"]["message"].as_str().unwrap();
    assert_eq!(
        message,
        "Esta locação tem pagamentos registrados. Remova os registros antes."
    );
    assert_eq!(months.count(RECORDS).await, 1);

    let line = months.get(&format!("months/{month}/changes")).await[0].clone();
    let id = line["id"].as_str().unwrap();
    let path = format!("{month}/records/{id}?rental_version=2&month_version=1");
    assert_eq!(months.send(("DELETE", &path), 1, json!({})).await.0, 200);
    let dismissal = format!("{month}/dismissal");
    assert_eq!(months.send(("POST", &dismissal), 2, json!({})).await.0, 200);
    let removed = months.scene.call("DELETE", &uri, Value::Null).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    let left = "SELECT (SELECT count(*) FROM properties.rental_months) \
         + (SELECT count(*) FROM properties.rental_month_records) \
         + (SELECT count(*) FROM properties.rental_month_events) \
         + (SELECT count(*) FROM properties.rental_controls) \
         + (SELECT count(*) FROM properties.rentals)";
    assert_eq!(months.count(left).await, 0);
}

#[sqlx::test(migrations = false)]
async fn two_months_at_once_never_pass_the_brokerage(pool: PgPool) {
    let months = Months::new(&pool, json!({ "brokerage_cents": 100_000 })).await;
    assert_eq!(months.set(1, -2, "current").await.0, 200);
    let of = |kind: &str, amount_cents: i64| json!({ "kind": kind, "amount_cents": amount_cents });
    for month in [month_in(-2), month_in(-1)] {
        let paid = months.add(month, 0, of("receipt", 250_000)).await;
        assert_eq!(paid.0, 200, "{}", paid.1);
    }
    let deduct = |month| {
        let mut record = of("deduction", 60_000);
        record["reason"] = "brokerage".into();
        months.add(month, 1, record)
    };
    let (one, other) = tokio::join!(deduct(month_in(-2)), deduct(month_in(-1)));
    let mut answers = [why(&one), why(&other)];
    answers.sort_unstable();
    assert_eq!(answers[0].0, 200);
    assert_eq!(answers[1], (422, Some("amount_cents"), None));
    let control = months.get("month-control").await;
    assert_eq!(control["brokerage_missing_cents"], 40_000);
    let taken = "SELECT count(*) FROM properties.rental_month_records WHERE reason = 'brokerage'";
    assert_eq!(months.count(taken).await, 1);
}

#[sqlx::test(migrations = false)]
async fn with_the_rent_paid_to_the_landlord_only_the_fee_is_received(pool: PgPool) {
    let direct = json!({ "brokerage_cents": 100_000, "management": { "rent_receiver": "landlord",
        "fee_cents": 25_000, "fee_percentage": null, "fee_base": null, "transfer_day": null } });
    let months = Months::new(&pool, direct).await;
    assert_eq!(months.set(1, -2, "current").await.0, 200);
    let month = month_in(-1);
    let half = json!({ "kind": "receipt", "amount_cents": 125_000 });
    let paid = months.add(month, 0, half).await;
    assert_eq!(paid.1["data"]["fee_to_receive_cents"], 12_500, "{}", paid.1);
    let fee = |amount_cents: i64, kind: &str| json!({ "kind": "fee", "amount_cents": amount_cents, "fee_kind": kind });
    let refused = months.add(month, 1, fee(12_501, "administration")).await;
    assert_eq!(why(&refused), (422, Some("amount_cents"), None));
    let transfer = json!({ "kind": "transfer", "amount_cents": 1, "confirms_advance": true,
        "contact_id": months.landlord });
    let refused = months.add(month, 1, transfer).await;
    assert_eq!(why(&refused), (422, Some("kind"), None));

    // The brokerage is apart from the fee of the month.
    let taken = months.add(month, 1, fee(100_000, "brokerage")).await;
    assert_eq!(
        taken.1["data"]["fee_to_receive_cents"], 12_500,
        "{}",
        taken.1
    );
    assert_eq!(taken.1["data"]["brokerage"], Value::Null);
    let taken = months.add(month, 2, fee(12_500, "administration")).await;
    let shown = &taken.1["data"];
    assert_eq!(
        (&shown["fee_to_receive_cents"], &shown["received_fee_cents"]),
        (&json!(0), &json!(12_500))
    );
    assert_eq!(shown["landlords"], json!([]));
    let lines = months.get(&format!("months/{month}/changes")).await;
    assert_eq!(lines[0]["content"]["fee_kind"], "administration");
    assert_eq!(lines[1]["content"]["fee_kind"], "brokerage");
    assert_eq!(lines[1]["content"]["reason"], Value::Null);
}
