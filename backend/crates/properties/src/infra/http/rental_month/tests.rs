use std::collections::BTreeSet;

use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::clock;
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;
use crate::application::usecases::property::{READ, READ_DOCUMENTS, WRITE};
use crate::enterprise::value_objects::rental_math::plus_months;
use crate::infra::http::rental::tests::{ASSISTANT, Scene, WHOLE};
use crate::infra::http::seen_tests::both_waiting;

fn month_in(months: i32) -> RentalMonth {
    let today = clock::business_date(clock::now());
    RentalMonth::of(plus_months(RentalMonth::of(today).first_day(), months))
}

fn managed() -> Value {
    json!({ "starts_on": month_in(-2).first_day().to_string(), "due_day": 1,
        "management": { "rent_receiver": "broker", "fee_cents": null,
            "fee_percentage": "10.00", "fee_base": "rent", "transfer_day": 5 } })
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
        let mut terms = managed();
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

    /// The contract of `new` with these charges, each with who pays it.
    async fn correct(
        &self,
        version: i64,
        charges: [(Option<i64>, Option<&str>); 2],
    ) -> (u16, Value) {
        let [(condominium, condominium_payer), (tax, tax_payer)] = charges;
        let mut terms = self.scene.terms(managed());
        terms["condominium_fee_cents"] = json!(condominium);
        terms["property_tax_cents"] = json!(tax);
        let body = json!({ "version": version, "terms": terms,
            "condominium_fee_payer": condominium_payer, "property_tax_payer": tax_payer });
        self.scene.call("PUT", &self.uri, body).await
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
    let mut terms = months.scene.terms(managed());
    terms["condominium_fee_cents"] = json!(48_000);
    let corrected = json!({ "version": 1, "terms": terms, "condominium_fee_payer": "with_rent" });
    let [correction, control] = ["correction-previews", "month-control-previews"]
        .map(|path| format!("{}/{path}", months.uri));
    for (method, uri, body) in [
        ("PUT", &months.uri, &corrected),
        ("POST", &correction, &corrected),
        ("POST", &control, &body),
    ] {
        let refused = api.json(&stranger, method, uri, body.clone()).await;
        assert_eq!(refused.0, 404, "{method} {uri}");
    }
    assert_eq!(months.count(EARLIER).await, 0);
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
async fn a_charge_that_enters_the_contract_asks_who_pays_it(pool: PgPool) {
    let months = Months::on(&pool).await;
    let [past, open, kept] = [-1, 0, 1].map(month_in);
    months.store(kept).await;
    let total = async |month: RentalMonth| months.get(&format!("months/{month}")).await;
    let (none, condominium) = ((None, None), Some(48_000));

    let refused = months.correct(2, [(condominium, None), none]).await;
    assert_eq!(why(&refused), (422, Some("condominium_fee_payer"), None));
    let tax = (Some(10_000), None);
    let refused = months
        .correct(2, [(condominium, Some("with_rent")), tax])
        .await;
    assert_eq!(why(&refused), (422, Some("property_tax_payer"), None));
    assert_eq!(months.get("month-control").await["rental_version"], 2);
    assert_eq!(total(open).await["total_cents"], 250_000);

    let chosen = [
        (condominium, Some("with_rent")),
        (Some(10_000), Some("tenant")),
    ];
    let saved = months.correct(2, chosen).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    let control = months.get("month-control").await;
    assert_eq!(control["condominium_fee"], "with_rent");
    assert_eq!(control["property_tax"], "tenant");
    assert_eq!(control["first_month"], month_in(-2).to_string());
    assert_eq!(control["charged_month"], "current");
    assert_eq!(total(open).await["total_cents"], 298_000);
    assert_eq!(total(past).await["total_cents"], 250_000);
    let stored = total(kept).await;
    assert_eq!(stored["total_cents"], 250_000);
    assert_eq!(stored["by_contract"]["total_cents"], 298_000);

    // Another amount of the same charge keeps the choice, which only changes in the control.
    let again = [(Some(50_000), Some("tenant")), (Some(10_000), None)];
    let refused = months.correct(3, again).await;
    assert_eq!(why(&refused), (422, Some("condominium_fee_payer"), None));
    let again = [(Some(50_000), None), (Some(10_000), None)];
    assert_eq!(months.correct(3, again).await.0, 200);
    assert_eq!(total(open).await["total_cents"], 300_000);
    assert_eq!(total(past).await["total_cents"], 250_000);

    // One that left and comes back is asked again.
    assert_eq!(months.correct(4, [none, none]).await.0, 200);
    assert_eq!(total(open).await["total_cents"], 250_000);
    let refused = months.correct(5, [(condominium, None), none]).await;
    assert_eq!(why(&refused), (422, Some("condominium_fee_payer"), None));

    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%\"condominium_fee_payer\"%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}

#[sqlx::test(migrations = false)]
async fn a_charge_without_a_choice_stays_out_until_the_control_is_adjusted(pool: PgPool) {
    let months = Months::on(&pool).await;
    months
        .run(
            "UPDATE properties.rentals SET condominium_fee_cents = 48000 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    let [past, month] = [-1, 0].map(|months| format!("months/{}", month_in(months)));
    let corrected = [(Some(50_000), None), (None, None)];
    assert_eq!(months.correct(2, corrected).await.0, 200);
    let control = months.get("month-control").await;
    assert_eq!(control["has_condominium_fee"], true);
    assert_eq!(control["condominium_fee"], Value::Null);
    assert_eq!(months.get(&month).await["total_cents"], 250_000);

    let body = json!({ "rental_version": 3, "charged_month": "current",
        "first_month": month_in(-2).to_string(), "condominium_fee": "with_rent" });
    let uri = format!("{}/month-control", months.uri);
    let adjusted = months.scene.call("PUT", &uri, body).await;
    assert_eq!(adjusted.0, 200, "{}", adjusted.1);
    assert_eq!(months.get(&month).await["total_cents"], 300_000);
    assert_eq!(months.get(&past).await["total_cents"], 250_000);

    // Saved again without another choice, it still counts from the same month.
    let again = json!({ "rental_version": 4, "charged_month": "current",
        "first_month": month_in(-1).to_string(), "condominium_fee": "with_rent" });
    assert_eq!(months.scene.call("PUT", &uri, again).await.0, 200);
    assert_eq!(months.get(&past).await["total_cents"], 250_000);
}

#[sqlx::test(migrations = false)]
async fn a_new_charge_changes_the_fee_only_from_the_current_month_on(pool: PgPool) {
    let months = Months::on(&pool).await;
    let mut terms = months.scene.terms(managed());
    terms["management"]["fee_base"] = json!("rent_and_charges");
    terms["condominium_fee_cents"] = json!(48_000);
    let body = json!({ "version": 2, "terms": terms, "condominium_fee_payer": "tenant" });
    let saved = months.scene.call("PUT", &months.uri, body).await;
    assert_eq!(saved.0, 200, "{}", saved.1);

    for (month, fee) in [(-1, 25_000), (0, 29_800), (1, 29_800)] {
        let month = months.get(&format!("months/{}", month_in(month))).await;
        assert_eq!(month["total_cents"], 250_000);
        assert_eq!(month["amounts"]["fee_cents"], fee);
        assert_eq!(month["contract_fee_cents"], fee);
    }
}

#[sqlx::test(migrations = false)]
async fn each_month_uses_the_correction_that_held_in_it(pool: PgPool) {
    let months = Months::on(&pool).await;
    let correct = async |version: i64, from: i32, charges: Value| {
        let mut terms = months.scene.terms(managed());
        terms["management"]["fee_base"] = json!("rent_and_charges");
        terms["condominium_fee_cents"] = charges[0].clone();
        terms["property_tax_cents"] = charges[2].clone();
        let body = json!({ "version": version, "terms": terms, "condominium_fee_payer": charges[1],
            "property_tax_payer": charges[3], "amounts_from": month_in(from).to_string() });
        let saved = months.scene.call("PUT", &months.uri, body).await;
        assert_eq!(saved.0, 200, "{}", saved.1);
    };
    let shown = async || {
        let mut shown = Vec::new();
        for month in [-2, -1, 0, 1] {
            let month = months.get(&format!("months/{}", month_in(month))).await;
            shown.push((
                month["total_cents"].as_i64().unwrap(),
                month["amounts"]["fee_cents"].as_i64().unwrap(),
            ));
        }
        shown
    };

    correct(2, -1, json!([48_000, "tenant", null, null])).await;
    let rent = (250_000, 25_000);
    let direct = (250_000, 29_800);
    assert_eq!(shown().await, [rent, direct, direct, direct]);

    correct(3, 0, json!([48_000, null, 10_000, "with_rent"])).await;
    let both = (260_000, 30_800);
    assert_eq!(shown().await, [rent, direct, both, both]);

    let body = json!({ "rental_version": 4, "charged_month": "current", "property_tax": "with_rent",
        "first_month": month_in(-2).to_string(), "condominium_fee": "with_rent" });
    let uri = format!("{}/month-control", months.uri);
    assert_eq!(months.scene.call("PUT", &uri, body).await.0, 200);
    let all = (308_000, 30_800);
    assert_eq!(shown().await, [rent, direct, all, all]);

    // Each row has its account, who corrected it and when, and none enters with another account.
    let owned: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.rental_earlier_amounts e \
         JOIN properties.rental_controls c USING (workspace_id, rental_id) \
         WHERE workspace_id = $1 AND e.member_id = c.turned_on_by_member_id \
         AND e.created_at > now() - interval '1 hour'",
    )
    .bind(months.scene.owner.workspace_id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((owned, months.count(EARLIER).await), (6, 6));
    let moved = sqlx::query("UPDATE properties.rental_earlier_amounts SET workspace_id = $1")
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await;
    let moved = moved.unwrap_err();
    assert!(
        moved
            .as_database_error()
            .unwrap()
            .is_foreign_key_violation()
    );
}

#[sqlx::test(migrations = false)]
async fn a_correction_counts_from_the_chosen_month_and_says_before_what_it_changes(pool: PgPool) {
    let months = Months::on(&pool).await;
    let [first, stored, now, next] = [-2, -1, 0, 1].map(|one| month_in(one).to_string());
    months.store(month_in(-1)).await;
    let choices = months.get("month-control").await["months_to_change_from"].clone();
    assert_eq!(choices, json!([first, now, next]));

    let body = |from: &str| {
        let mut terms = months.scene.terms(managed());
        terms["rent_cents"] = json!(300_000);
        json!({ "version": 2, "terms": terms, "amounts_from": from })
    };
    for from in [
        &month_in(-3).to_string(),
        &stored,
        &month_in(2).to_string(),
        "2027",
    ] {
        let refused = months.scene.call("PUT", &months.uri, body(from)).await;
        assert_eq!(why(&refused), (422, Some("amounts_from"), None), "{from}");
    }

    let previews = format!("{}/correction-previews", months.uri);
    let moves = async |body: Value| {
        let shown = months.scene.call("POST", &previews, body).await;
        assert_eq!(shown.0, 200, "{}", shown.1);
        shown.1["data"]["months"].clone()
    };
    let moved = |months: &[&String]| {
        let moved = months.iter().map(|month| {
            json!({ "month": month, "old_total_cents": 250_000, "new_total_cents": 300_000,
                "old_fee_cents": 25_000, "new_fee_cents": 30_000 })
        });
        Value::Array(moved.collect())
    };
    assert_eq!(moves(body(&next)).await, moved(&[&next]));
    let mut without_a_choice = body(&now);
    without_a_choice
        .as_object_mut()
        .unwrap()
        .remove("amounts_from");
    assert_eq!(moves(without_a_choice).await, moved(&[&now, &next]));
    assert_eq!(moves(body(&first)).await, moved(&[&first, &now, &next]));
    assert_eq!(months.count(EARLIER).await, 0);
    assert_eq!(months.get("month-control").await["rental_version"], 2);

    let saved = months.scene.call("PUT", &months.uri, body(&first)).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    for (month, total) in [(&first, 300_000), (&stored, 250_000), (&now, 300_000)] {
        let month = months.get(&format!("months/{month}")).await;
        assert_eq!(month["total_cents"], total);
    }
    let old = months.scene.call("POST", &previews, body(&now)).await;
    assert_eq!(old.0, 409);
}

#[sqlx::test(migrations = false)]
async fn a_mistake_and_its_undoing_leave_the_past_months_as_they_were(pool: PgPool) {
    let months = Months::on(&pool).await;
    let whole = async |totals: [i64; 3]| {
        for (month, total) in [-2, -1, 0].into_iter().zip(totals) {
            let read = months.get(&format!("months/{}", month_in(month))).await;
            assert_eq!(read["total_cents"], total, "{month}");
            assert_eq!(read["amounts"]["fee_cents"], total / 10);
        }
    };
    let terms = |condominium: Option<i64>| {
        let mut terms = months.scene.terms(managed());
        let base = if condominium.is_some() {
            "rent_and_charges"
        } else {
            "rent"
        };
        terms["management"]["fee_base"] = json!(base);
        terms["condominium_fee_cents"] = json!(condominium);
        terms
    };
    let correct = async |version: i64,
                         condominium: Option<i64>,
                         payer: Option<&str>,
                         from: Option<String>| {
        let body = json!({ "version": version, "terms": terms(condominium),
            "condominium_fee_payer": payer, "amounts_from": from });
        let saved = months.scene.call("PUT", &months.uri, body).await;
        assert_eq!(saved.0, 200, "{}", saved.1);
    };
    let first = Some(month_in(-2).to_string());
    correct(2, Some(48_000), Some("with_rent"), first).await;
    whole([298_000; 3]).await;

    // Taken out and put back.
    let out = json!({ "version": 3, "terms": terms(None) });
    let uri = format!("{}/correction-previews", months.uri);
    let preview = months.scene.call("POST", &uri, out).await.1;
    let moved: Vec<_> = preview["data"]["months"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["month"].clone())
        .collect();
    assert_eq!(
        moved,
        [
            json!(month_in(0).to_string()),
            json!(month_in(1).to_string())
        ]
    );
    correct(3, None, None, None).await;
    whole([298_000, 298_000, 250_000]).await;
    correct(4, Some(48_000), Some("with_rent"), None).await;
    whole([298_000; 3]).await;

    // Another answer to who pays, and the first one again.
    let uri = format!("{}/month-control", months.uri);
    for (version, payer, now) in [(5, "tenant", 250_000), (6, "with_rent", 298_000)] {
        let body = json!({ "rental_version": version, "charged_month": "current",
            "first_month": month_in(-2).to_string(), "condominium_fee": payer });
        assert_eq!(months.scene.call("PUT", &uri, body).await.0, 200);
        for (month, total) in [(-2, 298_000), (-1, 298_000), (0, now)] {
            let read = months.get(&format!("months/{}", month_in(month))).await;
            assert_eq!(read["total_cents"], total, "{payer} {month}");
            // The base of the fee has it, whoever pays.
            assert_eq!(read["amounts"]["fee_cents"], 29_800);
        }
    }
}

enum Change {
    Amount(i64),
    Payer(&'static str),
}

/// A condominium of 480, in the base of the fee, and two changes: the first counts from the current month, and the
/// second from the first one. Answers the total and the fee of the months, as saved, after comparing them with the preview.
async fn two_changes(pool: &PgPool, payer: Option<&str>, changes: [Change; 2]) -> [[i64; 2]; 3] {
    let mut start = managed();
    start["management"]["fee_base"] = json!("rent_and_charges");
    start["condominium_fee_cents"] = json!(48_000);
    let months = Months::new(pool, start.clone()).await;
    let control = |version: i64, payer: &str| {
        json!({ "rental_version": version, "charged_month": "current", "condominium_fee": payer,
            "first_month": month_in(-2).to_string() })
    };
    let put = async |path: &str, body: &Value| {
        let uri = format!("{}{path}", months.uri);
        let saved = months.scene.call("PUT", &uri, body.clone()).await;
        assert_eq!(saved.0, 200, "{}", saved.1);
    };
    put("/month-control", &control(1, payer.unwrap_or("tenant"))).await;
    // A contract from before the question.
    if payer.is_none() {
        months
            .run(
                "UPDATE properties.rental_controls SET condominium_fee = NULL \
                 WHERE workspace_id = $1 AND rental_id = $2",
            )
            .await;
    }
    let shown = async || {
        let mut shown = [[0; 2]; 3];
        for (month, shown) in [-2, -1, 0].into_iter().zip(&mut shown) {
            let month = months.get(&format!("months/{}", month_in(month))).await;
            let cents = [&month["total_cents"], &month["amounts"]["fee_cents"]];
            *shown = cents.map(|cents| cents.as_i64().unwrap());
        }
        shown
    };
    for ((version, from), change) in [(2, 0), (3, -2)].into_iter().zip(changes) {
        let from = month_in(from).to_string();
        let (path, preview, body) = match change {
            Change::Amount(cents) => {
                start["condominium_fee_cents"] = json!(cents);
                let terms = months.scene.terms(start.clone());
                let body = json!({ "version": version, "terms": terms, "amounts_from": from });
                ("", "/correction-previews", body)
            }
            Change::Payer(payer) => {
                let mut body = control(version, payer);
                body["payers_from"] = json!(from);
                ("/month-control", "/month-control-previews", body)
            }
        };
        let uri = format!("{}{preview}", months.uri);
        let moves = months.scene.call("POST", &uri, body.clone()).await.1;
        let mut expected = shown().await;
        for (month, expected) in [-2, -1, 0].into_iter().zip(&mut expected) {
            let moves = moves["data"]["months"].as_array().unwrap();
            let month = json!(month_in(month).to_string());
            if let Some(moved) = moves.iter().find(|one| one["month"] == month) {
                let cents = |name: &str| moved[name].as_i64().unwrap();
                assert_eq!(
                    [cents("old_total_cents"), cents("old_fee_cents")],
                    *expected
                );
                *expected = [cents("new_total_cents"), cents("new_fee_cents")];
            }
        }
        put(path, &body).await;
        assert_eq!(shown().await, expected);
    }
    shown().await
}

#[sqlx::test(migrations = false)]
async fn who_pays_from_an_older_month_leaves_the_amount_of_the_past(pool: PgPool) {
    let changes = [Change::Amount(60_000), Change::Payer("with_rent")];
    let past = [298_000, 29_800];
    assert_eq!(
        two_changes(&pool, Some("tenant"), changes).await,
        [past, past, [310_000, 31_000]]
    );
}

#[sqlx::test(migrations = false)]
async fn an_amount_from_an_older_month_leaves_who_paid_in_the_past(pool: PgPool) {
    let changes = [Change::Payer("with_rent"), Change::Amount(50_000)];
    // It is in the base of the fee, whoever pays.
    let past = [250_000, 30_000];
    assert_eq!(
        two_changes(&pool, Some("tenant"), changes).await,
        [past, past, [300_000, 30_000]]
    );
}

#[sqlx::test(migrations = false)]
async fn a_choice_that_was_missing_leaves_the_amount_of_the_past(pool: PgPool) {
    let changes = [Change::Amount(60_000), Change::Payer("with_rent")];
    let past = [298_000, 29_800];
    assert_eq!(
        two_changes(&pool, None, changes).await,
        [past, past, [310_000, 31_000]]
    );
}

#[sqlx::test(migrations = false)]
async fn who_pays_changes_from_the_chosen_month_and_says_before_what_it_changes(pool: PgPool) {
    let months = Months::on(&pool).await;
    let charge = [(Some(48_000), Some("with_rent")), (None, None)];
    assert_eq!(months.correct(2, charge).await.0, 200);
    let [past, now, next] = [-1, 0, 1].map(|one| month_in(one).to_string());
    let body = |payer: &str, from: &str| {
        json!({ "rental_version": 3, "charged_month": "current", "condominium_fee": payer,
            "first_month": month_in(-2).to_string(), "payers_from": from })
    };
    let previews = format!("{}/month-control-previews", months.uri);
    let moves = async |body: Value| {
        let shown = months.scene.call("POST", &previews, body).await;
        assert_eq!(shown.0, 200, "{}", shown.1);
        shown.1["data"]["months"].clone()
    };
    let moved = json!([{ "month": next, "old_total_cents": 298_000, "new_total_cents": 250_000,
        "old_fee_cents": 25_000, "new_fee_cents": 25_000 }]);
    assert_eq!(moves(body("tenant", &next)).await, moved);
    assert_eq!(moves(body("with_rent", &now)).await, json!([]));

    let uri = format!("{}/month-control", months.uri);
    let refused = body("tenant", &month_in(-3).to_string());
    let refused = months.scene.call("PUT", &uri, refused).await;
    assert_eq!(why(&refused), (422, Some("payers_from"), None));
    let saved = months.scene.call("PUT", &uri, body("tenant", &next)).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    for (month, total) in [(&past, 250_000), (&now, 298_000), (&next, 250_000)] {
        let month = months.get(&format!("months/{month}")).await;
        assert_eq!(month["total_cents"], total);
    }
}

#[sqlx::test(migrations = false)]
async fn corrections_at_the_same_time_add_a_new_charge_only_once(pool: PgPool) {
    let months = Months::on(&pool).await;
    let charges = [(Some(48_000), Some("with_rent")), (None, None)];
    let one = || months.correct(2, charges);
    let answers = tokio::join!(one(), one(), one(), one(), one(), one(), one(), one());
    let answers: [(u16, Value); 8] = answers.into();
    let saved = answers.iter().filter(|(status, _)| *status == 200).count();
    let refused = answers.iter().filter(|(status, _)| *status == 409).count();

    assert_eq!((saved, refused), (1, 7), "{answers:?}");
    let month = months.get(&format!("months/{}", month_in(0))).await;
    assert_eq!(month["total_cents"], 298_000);
    // The same page sent again.
    assert_eq!(one().await.0, 409);
    assert_eq!(months.get("month-control").await["rental_version"], 3);
}

#[sqlx::test(migrations = false)]
async fn a_charge_asks_nothing_in_a_rental_that_is_no_longer_managed(pool: PgPool) {
    let months = Months::on(&pool).await;
    let correct = async |version: i64, is_managed: bool, payer: Option<&str>| {
        let mut terms = months.scene.terms(managed());
        if !is_managed {
            terms["management"] = Value::Null;
        }
        terms["condominium_fee_cents"] = json!(48_000);
        let body = json!({ "version": version, "terms": terms, "condominium_fee_payer": payer });
        months.scene.call("PUT", &months.uri, body).await
    };

    let refused = correct(2, false, Some("with_rent")).await;
    assert_eq!(why(&refused), (422, Some("condominium_fee_payer"), None));
    let saved = correct(2, false, None).await;
    assert_eq!(saved.0, 200, "{}", saved.1);

    // Managed again, the months say that the choice is missing.
    let saved = correct(3, true, None).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    let control = months.get("month-control").await;
    assert_eq!(control["has_condominium_fee"], true);
    assert_eq!(control["condominium_fee"], Value::Null);
    let month = months.get(&format!("months/{}", month_in(0))).await;
    assert_eq!(month["total_cents"], 250_000);
}

#[sqlx::test(migrations = false)]
async fn a_charge_asks_nothing_while_the_months_are_off(pool: PgPool) {
    let months = Months::new(&pool, json!({})).await;
    let none = (None, None);
    let refused = months
        .correct(1, [(Some(48_000), Some("tenant")), none])
        .await;
    assert_eq!(why(&refused), (422, Some("condominium_fee_payer"), None));
    let terms = months.scene.terms(managed());
    let chosen = json!({ "version": 1, "terms": terms, "amounts_from": month_in(0).to_string() });
    let refused = months.scene.call("PUT", &months.uri, chosen).await;
    assert_eq!(why(&refused), (422, Some("amounts_from"), None));
    let saved = months.correct(1, [(Some(48_000), None), none]).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    assert_eq!(months.get("month-control").await["is_on"], false);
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
const EARLIER: &str = "SELECT count(*) FROM properties.rental_earlier_amounts";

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
async fn amounts_sent_twice_at_the_same_instant_change_the_month_once(pool: PgPool) {
    const EVENTS: &str = "SELECT count(*) FROM properties.rental_month_events";
    let months = Months::on(&pool).await;
    let month = month_in(-2);
    let little = json!({ "kind": "receipt", "amount_cents": 1_000 });
    assert_eq!(months.add(month, 0, little).await.0, 200);

    let twice = async |method: &str, path: String, version: i64, mut amounts: Value| {
        amounts["action_id"] = json!(Uuid::now_v7());
        let send = || months.send((method, &path), version, amounts.clone());
        let (one, other) = both_waiting(&pool, send(), send()).await;
        for answer in [one, other] {
            assert_eq!(answer.0, 200, "{path} {}", answer.1);
            assert_eq!(answer.1["data"]["version"], version + 1, "{path}");
        }
    };
    let amounts = json!({ "rent_cents": 240_000, "condominium_fee_cents": null,
        "property_tax_cents": null, "fee_cents": 24_000 });
    twice("PUT", format!("{month}/amounts"), 1, amounts).await;
    assert_eq!(months.count(EVENTS).await, 1);

    // The contract gives others by now.
    months
        .run(
            "UPDATE properties.rentals SET ended_on = (SELECT min(month) \
             FROM properties.rental_months WHERE rental_id = $2) WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    let shown = months.get(&format!("months/{month}")).await;
    let amounts = shown["by_contract"]["amounts"].clone();
    twice("POST", format!("{month}/contract-amounts"), 2, amounts).await;
    assert_eq!(months.count(EVENTS).await, 2);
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
    let charge = [(Some(48_000), Some("tenant")), (None, None)];
    assert_eq!(months.correct(2, charge).await.0, 200);
    months
        .run("UPDATE properties.rentals SET version = 2 WHERE workspace_id = $1 AND id = $2")
        .await;
    assert_eq!(months.count(EARLIER).await, 2);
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
         + (SELECT count(*) FROM properties.rental_earlier_amounts) \
         + (SELECT count(*) FROM properties.rentals)";
    assert_eq!(months.count(left).await, 0);
}

#[sqlx::test(migrations = false)]
async fn after_an_erasure_a_record_only_leaves_and_never_in_a_removed_property(pool: PgPool) {
    let months = Months::on(&pool).await;
    let month = month_in(-1);
    let receipt = json!({ "kind": "receipt", "amount_cents": 100_000 });
    for version in [0, 1] {
        let paid = months.add(month, version, receipt.clone()).await;
        assert_eq!(paid.0, 200, "{}", paid.1);
    }
    months
        .run(
            "UPDATE properties.rentals SET anonymized_parties = 1 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    let page = format!("months/{month}");
    assert_eq!(months.get(&page).await["actions"], json!(["remove_record"]));
    let refused = months.add(month, 2, receipt).await;
    assert_eq!(why(&refused), (409, Some("refused"), Some("person_erased")));
    let lines = months.get(&format!("{page}/changes")).await;
    let removal = |line: usize, version: i64| {
        let id = lines[line]["id"].as_str().unwrap();
        format!("{month}/records/{id}?rental_version=2&month_version={version}")
    };
    let removed = months.send(("DELETE", &removal(0, 2)), 2, json!({})).await;
    assert_eq!(removed.0, 200, "{}", removed.1);
    assert_eq!(removed.1["data"]["received_cents"], 100_000);

    sqlx::query("UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = id")
        .execute(&pool)
        .await
        .unwrap();
    let refused = months.send(("DELETE", &removal(1, 3)), 3, json!({})).await;
    assert_eq!(refused.0, 404, "{}", refused.1);
    let left = "SELECT count(*) FROM properties.rental_month_records WHERE removed_at IS NULL";
    assert_eq!(months.count(left).await, 1);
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
    let old = months.get(&format!("months/{}", month_in(-2))).await;
    assert_eq!(
        (&old["situation"], &old["late_tenants"]),
        (&json!("late"), &Value::Null)
    );
    let lines = months.get(&format!("months/{month}/changes")).await;
    assert_eq!(lines[0]["content"]["fee_kind"], "administration");
    assert_eq!(lines[1]["content"]["fee_kind"], "brokerage");
    assert_eq!(lines[1]["content"]["reason"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn only_a_late_month_paid_to_the_broker_says_how_to_write_to_the_tenant(pool: PgPool) {
    const WHATSAPP: &str = "+5562900000001";
    let months = Months::on(&pool).await;
    let owners = &months.scene.api.owners;
    let (account, lia) = (months.scene.owner.workspace_id(), months.scene.lia);
    let caio = owners.add(account, "Caio Inquilino");
    let add = "INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role) \
               VALUES ($1, $2, $3, 'tenant')";
    let add = sqlx::query(add).bind(account).bind(months.id).bind(caio);
    add.execute(&pool).await.unwrap();
    let late = format!("months/{}", month_in(-2));
    let tenants = async || months.get(&late).await["late_tenants"].clone();
    owners.make_company(lia);
    let shown = |id: Uuid, kind: &str, name: &str| json!({ "contact_id": id, "contact_type": kind, "name": name, "whatsapp": WHATSAPP });
    let both = json!([
        shown(caio, "person", "Caio Inquilino"),
        shown(lia, "company", "Lia Vizinha")
    ]);
    assert_eq!(tenants().await, both);

    // In no other reading, and never in what is kept.
    let read = async |uri: &str| months.scene.read(&months.scene.owner, uri).await;
    for uri in [
        format!("{}/months", months.uri),
        format!("{}/{late}/changes", months.uri),
        "/properties/rental-months?filter=late".into(),
        "/properties/rental-months/summary".into(),
        "/properties/rental-month-notices?kind=late".into(),
        format!("{}/rentals", months.scene.flat),
    ] {
        let answer = read(&uri).await.to_string();
        assert!(!answer.contains(WHATSAPP), "{uri} {answer}");
    }
    let half = json!({ "kind": "receipt", "amount_cents": 125_000 });
    let paid = months.add(month_in(-2), 0, half).await;
    assert_eq!(paid.1["data"]["late_tenants"], both, "{}", paid.1);
    let kept: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM kernel.outbox")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(!kept.is_empty() && !kept.iter().any(|one| one.contains(WHATSAPP)));

    owners.remove(caio);
    assert_eq!(
        tenants().await,
        json!([shown(lia, "company", "Lia Vizinha")])
    );
    owners.hide(lia);
    assert_eq!(tenants().await, Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_month_that_is_not_late_does_not_say_how_to_write_to_the_tenant(pool: PgPool) {
    let months = Months::on(&pool).await;
    let late = month_in(-2);
    let tenants = async |month: RentalMonth| {
        let shown = months.get(&format!("months/{month}")).await;
        shown["late_tenants"].is_null()
    };
    assert!(!tenants(late).await);
    let next = month_in(1);
    let advance = json!({ "kind": "receipt", "amount_cents": 1 });
    let early = months.add(next, 0, advance).await;
    assert_eq!(early.1["data"]["situation"], "due", "{}", early.1);
    assert!(tenants(next).await);
    let whole = json!({ "kind": "receipt", "amount_cents": 250_000 });
    let paid = months.add(late, 0, whole).await;
    assert_eq!(paid.1["data"]["situation"], "paid", "{}", paid.1);
    assert!(tenants(late).await);
}

#[sqlx::test(migrations = false)]
async fn the_page_the_sums_and_the_notices_show_the_whole_account(pool: PgPool) {
    let months = Months::on(&pool).await;
    let scene = &months.scene;
    let landlord: Uuid = months.landlord.parse().unwrap();
    let flat = scene.property("rent", &[landlord]).await;
    let direct = json!({ "starts_on": month_in(-2).first_day().to_string(), "due_day": 1,
        "management": { "rent_receiver": "landlord", "fee_cents": 25_000, "fee_percentage": null,
            "fee_base": null, "transfer_day": null } });
    let (_, other) = scene.register(&flat, direct).await;
    let other = format!("{flat}/rentals/{}", other["data"]["id"].as_str().unwrap());
    let control = json!({ "rental_version": 1, "charged_month": "current",
        "first_month": month_in(-2).to_string() });
    let uri = format!("{other}/month-control");
    assert_eq!(scene.call("PUT", &uri, control).await.0, 200);
    // The current one is late or not by the day of the test.
    for uri in [&months.uri, &other] {
        let uri = format!("{uri}/months/{}/dismissal", month_in(0));
        let versions = json!({ "rental_version": 2, "month_version": 0 });
        assert_eq!(scene.call("POST", &uri, versions).await.0, 200);
    }
    // Two receipts: the transfer is of the day of the first.
    let paid = month_in(-1);
    let on = paid.first_day().to_string();
    let path = format!("{paid}/records");
    let first = json!({ "record": { "kind": "receipt", "amount_cents": 100_000, "on": on } });
    assert_eq!(months.send(("POST", &path), 0, first).await.0, 200);
    let rest = json!({ "kind": "receipt", "amount_cents": 150_000 });
    assert_eq!(months.add(paid, 1, rest).await.0, 200);

    let read = async |path: &str| {
        let uri = format!("/properties/{path}");
        scene.read(&scene.owner, &uri).await
    };
    let of = |list: &Value| -> Vec<(String, String)> {
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let lines = list["data"].as_array().unwrap().iter();
        lines
            .map(|one| (text(&one["rental_id"]), text(&one["month"]["month"])))
            .collect()
    };
    let (ours, theirs) = (months.id.to_string(), other.rsplit_once('/').unwrap().1);
    let (old, last) = (month_in(-2).to_string(), paid.to_string());
    let late = read("rental-months?filter=late").await;
    let mut lines = of(&late);
    assert_eq!(lines[2], (theirs.to_owned(), last.clone()));
    lines.sort_unstable();
    let mut expected = vec![
        (ours.clone(), old.clone()),
        (theirs.to_owned(), old.clone()),
        (theirs.to_owned(), last.clone()),
    ];
    expected.sort_unstable();
    assert_eq!(lines, expected);
    assert_eq!(late["meta"]["total"], 3);
    let page = read("rental-months?filter=late&page=2&per_page=2").await;
    assert_eq!(page["data"], json!([late["data"][2]]));
    assert_eq!(of(&read("rental-month-notices?kind=late").await), of(&late));
    let to_transfer = read("rental-months?filter=to_transfer").await;
    assert_eq!(of(&to_transfer), [(ours.clone(), last.clone())]);
    let line = &to_transfer["data"][0];
    assert_eq!(line["month"], months.get("months?per_page=50").await[2]);
    let day = paid.first_day() + time::Duration::days(4);
    assert_eq!(line["month"]["transfer_on"], day.to_string());
    let mut names: Vec<_> = line.as_object().unwrap().keys().collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["code", "month", "property_id", "rental_id", "title"]
    );
    let to_do = "rental-month-notices?kind=transfer";
    assert_eq!(read(to_do).await["data"], to_transfer["data"]);

    let sums = read(&format!("rental-months/summary?due_month={old}")).await;
    assert_eq!(
        sums["data"],
        json!({ "due_month": old, "last_due_month": month_in(1).to_string(),
            "to_receive_cents": 275_000, "late_cents": 300_000, "to_transfer_cents": 225_000,
            "advanced_cents": 0, "excess_cents": 0, "fee_to_receive_cents": 0,
            "counts": { "all": 2, "late": 3, "to_transfer": 1, "fee_to_receive": 0,
                "to_check": 0 } })
    );
    let current = read("rental-months/summary").await;
    assert_eq!(current["data"]["due_month"], month_in(0).to_string());
    assert_eq!(current["data"]["counts"]["all"], 2);
    assert_eq!(read("rental-months").await["meta"]["total"], 2);
    for due_month in ["1999-12", "2101-01", "2027-13"] {
        for uri in ["rental-months", "rental-months/summary"] {
            let uri = format!("/properties/{uri}?due_month={due_month}");
            let refused = scene.call("GET", &uri, Value::Null).await;
            assert_eq!(why(&refused), (422, Some("due_month"), None), "{uri}");
        }
    }

    let stranger = scene.api.person(Uuid::now_v7(), &WHOLE);
    let uri = "/properties/rental-months?filter=late";
    assert_eq!(scene.read(&stranger, uri).await["data"], json!([]));

    // Not managed any more: only what was recorded, and out of the notices.
    months
        .run(
            "UPDATE properties.rentals SET rent_receiver = NULL, fee_percentage = NULL, \
             fee_base = NULL, transfer_day = NULL WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    assert_eq!(read(to_do).await["data"], json!([]));
    let kept = read("rental-months?filter=to_transfer").await;
    assert_eq!(kept["data"], to_transfer["data"]);
    assert_eq!(read("rental-months?filter=late").await["meta"]["total"], 2);
    // With somebody erased nothing more is recorded, and it leaves everything.
    months
        .run(
            "UPDATE properties.rentals SET anonymized_parties = 1 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    let sums = read("rental-months/summary").await;
    assert_eq!(sums["data"]["to_transfer_cents"], Value::Null);
    assert_eq!(
        sums["data"]["counts"],
        json!({ "all": 1, "late": 2, "to_transfer": 0, "fee_to_receive": 0, "to_check": 0 })
    );
}

impl Months {
    async fn account(&self, path: &str) -> Value {
        let uri = format!("/properties/rental-months{path}");
        self.scene.read(&self.scene.owner, &uri).await
    }
}

#[sqlx::test(migrations = false)]
async fn a_fee_earned_and_not_received_has_a_filter_and_a_sum(pool: PgPool) {
    let direct = json!({ "management": { "rent_receiver": "landlord", "fee_cents": 25_000,
        "fee_percentage": null, "fee_base": null, "transfer_day": null } });
    let months = Months::new(&pool, direct).await;
    assert_eq!(months.set(1, -2, "current").await.0, 200);
    let paid = month_in(-1);
    let whole = json!({ "kind": "receipt", "amount_cents": 250_000 });
    assert_eq!(months.add(paid, 0, whole).await.0, 200);

    let found = months.account("?filter=fee_to_receive").await;
    assert_eq!(found["meta"]["total"], 1);
    assert_eq!(found["data"][0]["month"]["month"], paid.to_string());
    assert_eq!(found["data"][0]["month"]["situation"], "paid");
    let sums = months.account("/summary").await["data"].clone();
    assert_eq!(sums["fee_to_receive_cents"], 25_000);
    assert_eq!(sums["counts"]["fee_to_receive"], 1);
    assert_eq!(sums["to_transfer_cents"], Value::Null);

    let fee = json!({ "kind": "fee", "amount_cents": 25_000, "fee_kind": "administration" });
    assert_eq!(months.add(paid, 1, fee).await.0, 200);
    let found = months.account("?filter=fee_to_receive").await;
    assert_eq!(found["data"], json!([]));
    let sums = months.account("/summary").await["data"].clone();
    assert_eq!(sums["fee_to_receive_cents"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_whole_month_of_a_rental_that_ended_waits_to_be_checked(pool: PgPool) {
    let months = Months::on(&pool).await;
    let (old, path) = (month_in(-2), format!("months/{}", month_in(-2)));
    let little = json!({ "kind": "receipt", "amount_cents": 1_000 });
    assert_eq!(months.add(old, 0, little).await.0, 200);
    let count = async |name: &str| {
        let sums = months.account("/summary").await;
        sums["data"]["counts"][name].as_i64().unwrap()
    };
    assert_eq!(count("to_check").await, 0);

    // On the first day of the month kept: the contract asks one day of it.
    months
        .run(
            "UPDATE properties.rentals SET ended_on = (SELECT min(month) \
             FROM properties.rental_months WHERE rental_id = $2) WHERE workspace_id = $1 AND id = $2",
        )
        .await;
    let shown = months.get(&path).await;
    let asked = shown["by_contract"]["total_cents"].as_i64().unwrap();
    assert!((8_000..9_000).contains(&asked), "{asked}");
    // Something is missing also by the contract: it is late, for that amount only.
    assert_eq!(
        (&shown["situation"], &shown["is_to_check"]),
        (&json!("late"), &json!(true))
    );
    let sums = months.account("/summary").await["data"].clone();
    assert_eq!(sums["late_cents"], asked - 1_000);
    // The month says the same as the sum. What may still be recorded in it is another number.
    assert_eq!(shown["late_cents"], sums["late_cents"]);
    assert_eq!(shown["missing_cents"], 249_000);
    assert_eq!(sums["counts"]["late"], 1);
    let found = months.account("?filter=to_check").await;
    assert_eq!(found["meta"]["total"], 1);
    assert_eq!(found["data"][0]["month"]["month"], old.to_string());
    let stranger = months.scene.api.person(Uuid::now_v7(), &WHOLE);
    let uri = "/properties/rental-months?filter=to_check";
    let theirs = months.scene.read(&stranger, uri).await;
    assert_eq!(theirs["data"], json!([]));

    // Paid up to what the contract asks: not late any more, and still to be checked.
    let rest = json!({ "kind": "receipt", "amount_cents": asked - 1_000 });
    let paid = months.add(old, 1, rest).await;
    assert_eq!(paid.1["data"]["situation"], "due", "{}", paid.1);
    assert_eq!(paid.1["data"]["days_late"], 0);
    assert_eq!(paid.1["data"]["late_cents"], 0);
    assert_eq!(paid.1["data"]["late_tenants"], Value::Null);
    assert_eq!([count("late").await, count("to_check").await], [0, 1]);

    let amounts = paid.1["data"]["by_contract"]["amounts"].clone();
    let used = months
        .send(("POST", &format!("{old}/contract-amounts")), 2, amounts)
        .await;
    assert_eq!(used.1["data"]["situation"], "paid", "{}", used.1);
    assert_eq!(used.1["data"]["is_to_check"], false);
    assert_eq!([count("late").await, count("to_check").await], [0, 0]);
}

/// 500 rentals, a fifth of them with the most months that a control may have, and 4 records in each of the
/// 60 before the current one. The scene also has a property for sale, which is not copied. Only an alarm: the
/// goal of 150 ms is measured with the production build.
#[sqlx::test(migrations = false)]
async fn the_page_of_a_large_account_never_becomes_drastically_slow(pool: PgPool) {
    let start = json!({ "starts_on": month_in(-119).first_day().to_string() });
    let months = Months::new(&pool, start).await;
    assert_eq!(months.set(1, -119, "current").await.0, 200);
    for sql in [
        "DO $$ DECLARE names TEXT; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ') INTO names FROM information_schema.columns \
         WHERE table_schema = 'properties' AND table_name = 'properties' \
         AND is_generated = 'NEVER' AND column_name NOT IN ('id', 'action_id', 'code_number'); \
         EXECUTE format('INSERT INTO properties.properties (id, action_id, code_number, %1$s) \
         SELECT gen_random_uuid(), gen_random_uuid(), code_number + n, %1$s \
         FROM properties.properties, generate_series(1, 499) n WHERE status = ''rented''', names); \
         END $$",
        "INSERT INTO properties.rentals SELECT (jsonb_populate_record(r, jsonb_build_object(\
         'id', gen_random_uuid(), 'action_id', gen_random_uuid(), 'property_id', p.id))).* \
         FROM properties.rentals r, properties.properties p \
         WHERE p.status = 'rented' AND p.id <> r.property_id",
        "INSERT INTO properties.rental_parties SELECT (jsonb_populate_record(party, \
         jsonb_build_object('rental_id', r.id))).* \
         FROM properties.rental_parties party, properties.rentals r WHERE r.id <> party.rental_id",
        "INSERT INTO properties.rental_controls SELECT (jsonb_populate_record(control, \
         jsonb_build_object('rental_id', r.id, 'first_month', CASE WHEN p.code_number % 5 = 0 \
         THEN control.first_month ELSE (control.first_month + interval '59 months')::date END))).* \
         FROM properties.rental_controls control, properties.rentals r \
         JOIN properties.properties p ON p.id = r.property_id WHERE r.id <> control.rental_id",
        "INSERT INTO properties.rental_months (workspace_id, rental_id, month, rent_cents, \
         fee_cents, contract_rent_cents, contract_fee_cents, rent_receiver, due_on, transfer_day, \
         created_at) SELECT control.workspace_id, control.rental_id, day, 250000, 25000, 250000, \
         25000, 'broker', day, 5, now() FROM properties.rental_controls control, \
         LATERAL (SELECT (min(first_month) + make_interval(months => 59 + n))::date AS day \
         FROM properties.rental_controls, generate_series(0, 59) n GROUP BY n) months",
        "INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, \
         action_id, kind, reason, happened_on, amount_cents, recorded_by_member_id, created_at) \
         SELECT gen_random_uuid(), workspace_id, rental_id, month, gen_random_uuid(), kind, reason, \
         month, cents, gen_random_uuid(), now() FROM properties.rental_months, \
         (VALUES ('receipt', NULL, 125000), ('receipt', NULL, 125000), \
         ('deduction', 'repair', 10000), ('transfer', NULL, 200000)) one (kind, reason, cents)",
        "ANALYZE properties.properties, properties.rentals, properties.rental_controls, \
         properties.rental_months, properties.rental_month_records",
    ] {
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    }
    let scene = &months.scene;
    for (uri, field, expected) in [
        ("rental-months?filter=to_transfer", "/meta/total", 30_000),
        ("rental-months/summary", "/data/counts/to_transfer", 30_000),
        ("rental-month-notices?kind=transfer", "/meta/total", 30_000),
    ] {
        let uri = format!("/properties/{uri}");
        let start = std::time::Instant::now();
        let answer = scene.read(&scene.owner, &uri).await;
        let took = start.elapsed();
        println!("{uri} {took:?}");
        assert_eq!(answer.pointer(field), Some(&json!(expected)), "{uri}");
        assert!(took < std::time::Duration::from_secs(15), "{uri} {took:?}");
    }
}

/// Of what happened before the property arrived, nobody says who did it. The database only takes it as arrived.
#[sqlx::test(migrations = false)]
async fn every_history_reads_what_came_without_its_author(pool: PgPool) {
    let months = Months::on(&pool).await;
    let month = month_in(-1);
    let receipt = json!({ "kind": "receipt", "amount_cents": 150_000 });
    let paid = months.add(month, 0, receipt).await;
    assert_eq!(paid.0, 200, "{}", paid.1);
    sqlx::raw_sql(
        "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, \
         is_exclusive, starts_on, registered_by_member_id, created_at) \
         SELECT id, workspace_id, id, id, 'rent', 'Bia Inventada', false, '2026-01-01', id, now() \
         FROM properties.properties; \
         INSERT INTO properties.authorization_events (id, workspace_id, authorization_id, kind, occurred_at, \
         has_arrived) SELECT id, workspace_id, id, 'registered', now(), true FROM properties.properties; \
         DELETE FROM properties.price_changes; \
         INSERT INTO properties.price_changes (id, workspace_id, property_id, kind, changed_at, has_arrived) \
         SELECT uuidv7(), workspace_id, id, 'rent', now(), true FROM properties.properties; \
         INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, changed_at, has_arrived) \
         SELECT uuidv7(), workspace_id, id, unnest(ARRAY['status_changed', 'updated']), '{}', now(), true \
         FROM properties.properties; \
         UPDATE properties.history SET has_arrived = true, changed_by_member_id = NULL; \
         UPDATE properties.rental_events SET has_arrived = true, member_id = NULL; \
         UPDATE properties.rental_month_records SET has_arrived = true, recorded_by_member_id = NULL; \
         INSERT INTO properties.rental_month_events (id, workspace_id, rental_id, month, action_id, kind, \
         old_rent_cents, old_fee_cents, new_rent_cents, new_fee_cents, occurred_at, has_arrived) \
         SELECT uuidv7(), workspace_id, rental_id, month, uuidv7(), 'amounts_changed', 250000, 0, 240000, 0, now(), \
         true FROM properties.rental_months",
    )
    .execute(&pool)
    .await
    .unwrap();

    let scene = &months.scene;
    let property = scene.flat.rsplit('/').next().unwrap();
    for uri in [
        format!("{}/history", scene.flat),
        format!("{}/price-changes", scene.flat),
        format!("{}/authorizations/{property}/changes", scene.flat),
        format!("{}/changes", months.uri),
        format!("{}/months/{month}/changes", months.uri),
    ] {
        let read = scene.read(&scene.owner, &uri).await;
        let lines = read["data"].as_array().unwrap();
        assert!(!lines.is_empty(), "{uri}");
        for line in lines {
            assert_eq!(line["changed_by"], Value::Null, "{uri}: {line}");
        }
    }
    let history = format!("{}/history", scene.flat);
    let history = scene.read(&scene.owner, &history).await;
    let lines = history["data"].as_array().unwrap();
    let of = |kind: &str| lines.iter().find(|line| line["kind"] == kind).unwrap();
    assert_eq!(of("status_changed").get("to_status"), None);
    assert_eq!(of("updated")["sections"], json!([]));
}

/// Without the door that closes the months to the agencies: with it every answer is 404 and proves nothing.
#[sqlx::test(migrations = false)]
async fn in_an_agency_the_list_the_sums_and_the_notices_are_only_of_who_sees_the_property(
    pool: PgPool,
) {
    let months = Months::on(&pool).await;
    let scene = &months.scene;
    let flat = scene.property("rent", &[scene.rui]).await;
    let terms = json!({ "starts_on": month_in(-2).first_day().to_string(), "due_day": 1,
        "rent_cents": 100_000, "management": { "rent_receiver": "broker", "fee_cents": null,
            "fee_percentage": "10.00", "fee_base": "rent", "transfer_day": 5 } });
    let (status, saved) = scene.register(&flat, terms).await;
    assert_eq!(status, 201, "{saved}");
    let another = saved["data"]["id"].as_str().unwrap().to_owned();
    let uri = format!("{flat}/rentals/{another}");
    let control = json!({ "rental_version": 1, "charged_month": "current",
        "first_month": month_in(-2).to_string() });
    let path = format!("{uri}/month-control");
    assert_eq!(scene.call("PUT", &path, control).await.0, 200);
    // In each one, a month is late and another was paid and waits to be transferred.
    let paid = month_in(-1);
    for (uri, amount_cents) in [(&months.uri, 250_000), (&uri, 100_000)] {
        let receipt = json!({ "action_id": Uuid::now_v7(), "rental_version": 2, "month_version": 0,
            "record": { "kind": "receipt", "on": paid.first_day().to_string(),
                "amount_cents": amount_cents } });
        let path = format!("{uri}/months/{paid}/records");
        assert_eq!(scene.call("POST", &path, receipt).await.0, 200);
    }

    let open = router(&scene.api.context);
    let ask = async |who: &Actor, path: &str| {
        let request = Request::get(format!("/properties/{path}"));
        let request = request.body(Body::empty()).unwrap();
        let router = open.clone().layer(Extension(who.clone()));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap())
    };
    let rentals_of = |lines: &[Value]| -> BTreeSet<String> {
        let id = |line: &Value| line["rental_id"].as_str().unwrap().to_owned();
        lines.iter().map(id).collect()
    };
    // Which rentals the person reads, and the sums, after comparing them with the lines and the notices.
    let read = async |who: &Actor| {
        let (status, answer) = ask(who, "rental-months/summary").await;
        assert_eq!(status, 200, "{answer}");
        let sums = answer["data"].clone();
        let mut rentals = BTreeSet::new();
        for (filter, field) in [
            ("all", None),
            ("late", Some("late_cents")),
            ("to_transfer", Some("to_transfer_cents")),
            ("fee_to_receive", None),
            ("to_check", None),
        ] {
            let path = format!("rental-months?filter={filter}&per_page=50");
            let (status, listed) = ask(who, &path).await;
            assert_eq!(status, 200, "{filter} {listed}");
            assert_eq!(listed["meta"]["total"], sums["counts"][filter], "{filter}");
            let lines = listed["data"].as_array().unwrap();
            if let Some(field) = field {
                let cents = lines
                    .iter()
                    .map(|line| line["month"][field].as_i64().unwrap());
                let total: i64 = cents.sum();
                assert_eq!(total, sums[field].as_i64().unwrap_or_default(), "{field}");
            }
            rentals.append(&mut rentals_of(lines));
        }
        for kind in ["late", "transfer"] {
            let (status, told) = ask(who, &format!("rental-month-notices?kind={kind}")).await;
            assert_eq!(status, 200, "{kind} {told}");
            assert_eq!(
                rentals_of(told["data"].as_array().unwrap()),
                rentals,
                "{kind}"
            );
        }
        (rentals, sums)
    };

    let both = BTreeSet::from([months.id.to_string(), another.clone()]);
    let whole = read(&scene.owner).await;
    assert_eq!(whole.0, both);

    let account = scene.owner.workspace_id();
    let person = |permissions: &[&str], member_id| {
        let person = scene.api.person(account, permissions);
        person.in_agency(member_id)
    };
    let broker = [READ, WRITE, READ_DOCUMENTS, "customer:read"];
    let captors = [Uuid::now_v7(), Uuid::now_v7()];
    let owner = person(&WHOLE, Uuid::now_v7());
    let [of_one, of_another] = captors.map(|id| person(&broker, id));
    let colleague = person(&broker, Uuid::now_v7());
    // Also who was the captor before becoming the assistant.
    let assistants = [captors[0], Uuid::now_v7()].map(|id| person(&ASSISTANT, id));
    let elsewhere = scene.api.person(Uuid::now_v7(), &WHOLE);
    let nothing = read(&elsewhere.in_agency(Uuid::now_v7())).await;
    assert!(nothing.0.is_empty());
    for belongs_to in ["agency", "captor"] {
        for (uri, captor) in [&scene.flat, &flat].into_iter().zip(captors) {
            let id: Uuid = uri.replace("/properties/", "").parse().unwrap();
            let given = "UPDATE properties.properties SET belongs_to = $1, captor_member_id = $2 \
                         WHERE id = $3";
            let given = sqlx::query(given).bind(belongs_to).bind(captor).bind(id);
            given.execute(&pool).await.unwrap();
        }
        assert_eq!(read(&owner).await, whole, "{belongs_to}");
        let (one, other) = (read(&of_one).await, read(&of_another).await);
        assert_eq!(one.0, BTreeSet::from([months.id.to_string()]));
        assert_eq!(other.0, BTreeSet::from([another.clone()]));
        for field in ["to_receive_cents", "late_cents", "to_transfer_cents"] {
            let [one, other, whole] =
                [&one, &other, &whole].map(|(_, sums)| sums[field].as_i64().unwrap());
            assert!(one > 0 && other > 0, "{field}");
            assert_eq!(one + other, whole, "{field}");
        }
        // The same as in an account without any rental.
        assert_eq!(read(&colleague).await, nothing, "{belongs_to}");
        for assistant in &assistants {
            for path in [
                "rental-months",
                "rental-months/summary",
                "rental-month-notices?kind=late",
            ] {
                assert_eq!(ask(assistant, path).await.0, 403, "{path}");
            }
        }
    }

    // One broker leaves, and the property waits to go too: only who manages still reads it.
    let leaving = "UPDATE properties.properties SET leaving_since = now() \
                   WHERE captor_member_id = $1";
    let leaving = sqlx::query(leaving).bind(captors[0]);
    leaving.execute(&pool).await.unwrap();
    assert_eq!(read(&of_one).await, nothing);
    assert_eq!(read(&owner).await, whole);
}

#[sqlx::test(migrations = false)]
async fn the_numbers_of_a_dashboard_are_the_ones_of_the_page_and_closed_to_an_agency(pool: PgPool) {
    let months = Months::on(&pool).await;
    let scene = &months.scene;
    let numbers = crate::rental_month_numbers(pool.clone());
    for due_month in [None, Some(month_in(-1)), Some(month_in(-9))] {
        let query = due_month.map_or(String::new(), |month| format!("?due_month={month}"));
        let page = months.account(&format!("/summary{query}")).await["data"].clone();
        let read = numbers.handle(&scene.owner, due_month).await.unwrap();
        assert_eq!(page["due_month"], read.due_month.to_string());
        assert_eq!(page["to_receive_cents"], read.sums.to_receive_cents);
        assert_eq!(page["late_cents"], read.sums.late_cents);
        assert_eq!(
            page["to_transfer_cents"],
            json!(read.sums.to_transfer_cents)
        );
        assert_eq!(
            page["fee_to_receive_cents"],
            json!(read.sums.fee_to_receive_cents)
        );
        assert!(read.sums.late_cents > 0);
    }

    let account = scene.owner.workspace_id();
    let whole = scene.api.person(account, &WHOLE);
    let status = async |who: &Actor| {
        let refused = numbers.handle(who, None).await;
        refused.err().map(|error| error.status().as_u16())
    };
    assert_eq!(status(&whole).await, None);
    assert_eq!(status(&whole.in_agency(Uuid::now_v7())).await, Some(404));
    assert_eq!(
        status(&scene.api.person(account, &ASSISTANT)).await,
        Some(403)
    );
    let finance = [READ_DOCUMENTS, "finance:access"];
    assert_eq!(
        status(&scene.api.person(account, &finance)).await,
        Some(403)
    );
}
