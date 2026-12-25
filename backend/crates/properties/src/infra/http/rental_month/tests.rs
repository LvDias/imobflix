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
            landlord: saved["landlords"][0]["id"].as_str().unwrap().into(),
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
