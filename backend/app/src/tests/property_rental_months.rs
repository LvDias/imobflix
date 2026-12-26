use super::deal_properties::read;
use super::property_owners::{contact, set_owners, takes_the_role};
use super::property_rentals::{anonymize, ended_rental, ready};
use super::*;

/// Every route of the months, with what it takes.
fn requests() -> Vec<(&'static str, String, Value)> {
    let id = Uuid::now_v7;
    let rental = format!("/api/properties/{}/rentals/{}", id(), id());
    let month = format!("{rental}/months/2027-01");
    let versions = json!({ "rental_version": 1, "month_version": 0 });
    let query = "rental_version=1&month_version=1";
    let amounts = with(
        &versions,
        json!({ "action_id": id(), "rent_cents": 250_000, "condominium_fee_cents": null,
            "property_tax_cents": null, "fee_cents": 25_000 }),
    );
    let control = json!({ "rental_version": 1, "first_month": "2027-01",
        "charged_month": "previous", "condominium_fee": "with_rent", "property_tax": null });
    let mut requests = vec![
        ("GET", format!("{rental}/month-control"), Value::Null),
        ("GET", format!("{rental}/months"), Value::Null),
        ("GET", month.clone(), Value::Null),
        ("GET", format!("{month}/changes"), Value::Null),
        (
            "GET",
            "/api/properties/rental-months?filter=to_transfer".into(),
            Value::Null,
        ),
        (
            "GET",
            "/api/properties/rental-months/summary?due_month=2027-02".into(),
            Value::Null,
        ),
        (
            "GET",
            "/api/properties/rental-month-notices?kind=late".into(),
            Value::Null,
        ),
        ("PUT", format!("{rental}/month-control"), control),
        ("PUT", format!("{month}/amounts"), amounts.clone()),
        ("POST", format!("{month}/contract-amounts"), amounts),
        ("POST", format!("{month}/dismissal"), versions),
        ("DELETE", format!("{month}/dismissal?{query}"), Value::Null),
        (
            "DELETE",
            format!("{month}/records/{}?{query}", id()),
            Value::Null,
        ),
    ];
    for record in [
        json!({ "kind": "receipt", "late_charges_cents": 100 }),
        json!({ "kind": "return" }),
        json!({ "kind": "deduction", "reason": "brokerage", "confirms_advance": true }),
        json!({ "kind": "transfer", "contact_id": id() }),
        json!({ "kind": "fee", "fee_kind": "administration" }),
    ] {
        requests.push(("POST", format!("{month}/records"), recorded(&record)));
    }
    requests
}

fn with(one: &Value, other: Value) -> Value {
    let mut all = one.as_object().unwrap().clone();
    all.extend(other.as_object().unwrap().clone());
    Value::Object(all)
}

fn recorded(record: &Value) -> Value {
    let record = with(record, json!({ "on": "2027-02-10", "amount_cents": 1 }));
    json!({ "action_id": Uuid::now_v7(), "rental_version": 1, "month_version": 0,
        "record": record })
}

#[sqlx::test(migrations = false)]
async fn each_role_reaches_the_months_as_the_files_of_customers(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    takes_the_role(&pool, &bia, &owner, "assistant").await;
    let session = bia.sign_in(&router).await;
    for (role, expected) in [
        ("assistant", 403),
        ("finance", 403),
        // Nothing is stored yet.
        ("broker", 404),
        ("admin", 404),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        for (method, uri, body) in requests() {
            let (status, answer) = call(&router, &session, method, &uri, body).await;
            // The ones of the account are empty, and not missing.
            let is_of_account = uri.starts_with("/api/properties/rental-month");
            let expected = if is_of_account && expected == 404 {
                200
            } else {
                expected
            };
            assert_eq!(status, expected, "{role} {method} {uri} {answer}");
        }
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_month_that_is_none_and_a_field_of_another_kind_are_refused(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rental = format!("/api/properties/{0}/rentals/{0}/months", Uuid::now_v7());
    let uri = format!("{rental}/2027-01/records");
    for record in [
        json!({ "kind": "receipt", "contact_id": Uuid::now_v7() }),
        json!({ "kind": "transfer" }),
        json!({ "kind": "fee", "fee_kind": "administration", "confirms_advance": true }),
        json!({ "kind": "deposit" }),
    ] {
        let (status, answer) = call(&router, &session, "POST", &uri, recorded(&record)).await;
        assert_eq!(status, 422, "{record} {answer}");
    }
    let valid = recorded(&json!({ "kind": "return" }));
    let uri = format!("{rental}/2027-13/records");
    assert_eq!(call(&router, &session, "POST", &uri, valid).await.0, 404);
}

/// With the role that the API has in production.
#[sqlx::test(migrations = false)]
async fn what_was_recorded_is_never_rewritten_nor_lost_with_the_rental(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let mut body = ready.registration.clone();
    body["terms"]["management"] = json!({ "rent_receiver": "broker", "fee_cents": 25_000,
        "fee_percentage": null, "fee_base": null, "transfer_day": 5 });
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let (status, saved) = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(status, 201, "{saved}");
    let one = format!(
        "{}/{}",
        ready.rentals,
        saved["data"]["id"].as_str().unwrap()
    );
    for (version, charged) in [(1, "previous"), (2, "current")] {
        let control = json!({ "rental_version": version, "first_month": "2026-01",
            "charged_month": charged });
        let uri = format!("{one}/month-control");
        let (status, saved) = call(&router, &session, "PUT", &uri, control).await;
        assert_eq!(status, 200, "{saved}");
    }

    let run = async |sql: &'static str| sqlx::query(sql).execute(&app).await;
    let month = "INSERT INTO properties.rental_months (workspace_id, rental_id, month, rent_cents, fee_cents, \
         contract_rent_cents, contract_fee_cents, rent_receiver, due_on, created_at) \
         SELECT workspace_id, id, '2026-01-01', 250000, 25000, 250000, 25000, 'broker', '2026-01-05', now() \
         FROM properties.rentals";
    run(month).await.unwrap();
    let transfer = "INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, action_id, kind, \
         happened_on, amount_cents, contact_id, recorded_by_member_id, created_at) \
         SELECT id, workspace_id, id, '2026-01-01', id, 'transfer', '2026-01-05', 1, id, id, now() \
         FROM properties.rentals";
    run(transfer).await.unwrap();
    let event = "INSERT INTO properties.rental_month_events (id, workspace_id, rental_id, month, kind, member_id, occurred_at) \
         SELECT id, workspace_id, id, '2026-01-01', 'dismissed', id, now() FROM properties.rentals";
    run(event).await.unwrap();

    for (sql, code) in [
        (
            "UPDATE properties.rental_month_records SET amount_cents = 2",
            "42501",
        ),
        (
            "UPDATE properties.rental_month_records SET happened_on = now()",
            "42501",
        ),
        (
            "UPDATE properties.rental_month_events SET kind = 'dismissal_undone'",
            "42501",
        ),
        // Above the rent.
        (
            "UPDATE properties.rental_months SET fee_cents = 250001",
            "23514",
        ),
        // The one of a removed transfer goes at once.
        (
            "UPDATE properties.rental_month_records SET removed_at = now(), removed_by_member_id = id",
            "23514",
        ),
        ("DELETE FROM properties.rentals", "23503"),
        ("DELETE FROM properties.rental_months", "23503"),
    ] {
        let refused = run(sql).await.unwrap_err();
        let refused = refused
            .as_database_error()
            .unwrap()
            .code()
            .unwrap()
            .into_owned();
        assert_eq!(refused, code, "{sql}");
    }
    for (kind, reason, late_charges, contact) in [
        ("return", "NULL", 0, "id"),
        ("deduction", "NULL", 0, "NULL"),
        ("deduction", "'administration'", 0, "NULL"),
        ("receipt", "'other'", 0, "NULL"),
        ("fee", "'brokerage'", 1, "NULL"),
    ] {
        let sql = format!(
            "INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, action_id, kind, reason, \
             happened_on, amount_cents, late_charges_cents, contact_id, recorded_by_member_id, created_at) \
             SELECT gen_random_uuid(), workspace_id, id, '2026-01-01', gen_random_uuid(), '{kind}', {reason}, \
             '2026-01-05', 1, {late_charges}, {contact}, id, now() FROM properties.rentals"
        );
        let refused = sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&app).await;
        let refused = refused.unwrap_err();
        let refused = refused
            .as_database_error()
            .unwrap()
            .code()
            .unwrap()
            .into_owned();
        assert_eq!(refused, "23514", "{kind} {reason}");
    }

    let uri = format!("{one}?version=3");
    let refused = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(refused.0, 409, "{}", refused.1);
    // The removed one does not hold it: its months, records and history go first, and then the rental.
    run("UPDATE properties.rental_month_records \
         SET removed_at = now(), removed_by_member_id = id, contact_id = NULL")
    .await
    .unwrap();
    let removed = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM properties.rental_controls) \
         + (SELECT count(*) FROM properties.rental_months) \
         + (SELECT count(*) FROM properties.rental_earlier_amounts)",
    )
    .fetch_one(&app)
    .await
    .unwrap();
    assert_eq!(left, 0);
    app.close().await;
}

/// It ended, and the owner of today was never in it: nobody holds the erasure, and only the payment recorded by
/// mistake holds the rental.
#[sqlx::test(migrations = false)]
async fn a_mistake_leaves_also_after_the_next_owner_is_anonymized(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let managed = json!({ "management": { "rent_receiver": "broker", "fee_cents": 25_000,
        "fee_percentage": null, "fee_base": null, "transfer_day": 5 } });
    let (one, _) = ended_rental(&router, &session, &ready, managed, "2026-01-15").await;
    let control =
        json!({ "rental_version": 2, "first_month": "2026-01", "charged_month": "current" });
    let uri = format!("{one}/month-control");
    let (status, saved) = call(&router, &session, "PUT", &uri, control).await;
    assert_eq!(status, 200, "{saved}");
    let month = format!("{one}/months/2026-01");
    let receipt = json!({ "action_id": Uuid::now_v7(), "rental_version": 3, "month_version": 0,
        "record": { "kind": "receipt", "on": "2026-01-10", "amount_cents": 1_000 } });
    let records = format!("{month}/records");
    let (status, paid) = call(&router, &session, "POST", &records, receipt.clone()).await;
    assert_eq!(status, 200, "{paid}");

    let caio = json!({ "name": "Caio Inventado", "whatsapp": "62900000007" });
    let caio = contact(&router, &session, caio).await;
    let id = ready.rentals.split('/').nth(3).unwrap();
    let version = read(&router, &session, &format!("/api/properties/{id}")).await;
    let version = version["data"]["version"].as_i64().unwrap();
    let set = set_owners(&router, &session, id, (version, &[&caio])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let erased = anonymize(&router, &session, &caio, "Caio Inventado").await;
    assert_eq!(erased.0, 204, "{}", erased.1);

    let shown = read(&router, &session, &month).await["data"].clone();
    assert_eq!(shown["actions"], json!(["remove_record"]));
    let mut another = receipt;
    another["action_id"] = json!(Uuid::now_v7());
    another["rental_version"] = shown["rental_version"].clone();
    another["month_version"] = shown["version"].clone();
    let refused = call(&router, &session, "POST", &records, another).await;
    assert_eq!(refused.0, 409, "{}", refused.1);
    let rental = format!("{one}?version={}", shown["rental_version"]);
    let held = call(&router, &session, "DELETE", &rental, Value::Null).await;
    assert_eq!(held.0, 409, "{}", held.1);

    let lines = read(&router, &session, &format!("{month}/changes")).await;
    let record = lines["data"][0]["id"].as_str().unwrap();
    let uri = format!(
        "{records}/{record}?rental_version={}&month_version={}",
        shown["rental_version"], shown["version"]
    );
    let removed = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(removed.0, 200, "{}", removed.1);
    assert_eq!(removed.1["data"]["actions"], json!([]));
    let removed = call(&router, &session, "DELETE", &rental, Value::Null).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    app.close().await;
}
